//! The world, the player and the entities around it, straight from the game.
//!
//! [`LocalPlayer`], [`Entity`] and the others hold a reference to the object of the game and
//! copy nothing: each method asks for just that value, as it is right now. They are made with
//! [`java_object`]; to ask for something else, add a method there.
//!
//! ```
//! use client::world::LocalPlayer;
//! use module::configuration::{self, Config};
//! use module::events::EventBus;
//!
//! #[derive(Config, Debug)]
//! #[config(running = Self::can_run)]
//! struct Boost {
//!     while_swimming: bool,
//! }
//!
//! impl Boost {
//!     fn can_run(&self, _: &EventBus) -> bool {
//!         self.while_swimming || LocalPlayer::get().is_some_and(|it| !it.is_swimming())
//!     }
//! }
//! ```
//!
//! Only ask on the game's thread, where events are emitted; packets come on another one.
//! Without the game, as in tests, there is no player. What the player shall do is an
//! [action](crate::action).

mod effect;
mod entity;
mod game;
mod item;
mod player;
mod sidebar;
pub mod simulation;
mod text;

use bindings::net::minecraft;
use bindings::net::minecraft::client::Minecraft;
use bindings::net::minecraft::client::multiplayer::ClientLevel;
use bindings::net::minecraft::world::InteractionHand;
use bindings::net::minecraft::world::entity::EquipmentSlot;
use bindings::net::minecraft::world::entity::player::Input;
use bindings::net::minecraft::world::level::{
    BlockGetter, ClipContext, ClipContext_Block, ClipContext_Fluid,
};
use bindings::net::minecraft::world::phys::{
    AABB, BlockHitResult, HitResult, HitResult_Type, Vec3,
};
use bindings::{Env, IntoJava, Result, java_enum, java_object, java_struct};

use crate::item::{ArmorSlot, Hand};
use crate::{Aabb, DVec3, DirectionalInput, Rotation};

pub use effect::Effect;
pub use entity::Entity;
pub use game::{Game, Key};
pub use item::{HeldItem, WeaponKind, enchantment_level};
pub use player::{AttackRange, Crosshair, LocalPlayer, NO_COOLDOWN_SPEED, player_view};
pub use sidebar::Sidebar;

java_enum! { Hand => InteractionHand { Main = main_hand, Off = off_hand } }

java_enum! {
    ArmorSlot => EquipmentSlot { Head = head, Chest = chest, Legs = legs, Feet = feet }
}

java_struct! {
    Aabb => AABB::new_double_double_double_double_double_double {
        min.x = min_x,
        min.y = min_y,
        min.z = min_z,
        max.x = max_x,
        max.y = max_y,
        max.z = max_z,
    }
}

java_struct! {
    DirectionalInput => Input {
        forwards = forward,
        backwards = backward,
        left = left,
        right = right,
    }
}

/// What of the blocks is in the way of a ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shapes {
    /// What the game draws an outline around, and the player clicks on.
    Outline,
    /// What entities collide with, and cannot see through.
    Collider,
}

java_enum! { Shapes => ClipContext_Block { Outline = outline, Collider = collider } }

/// The world that the player is in.
#[java_object(ClientLevel)]
pub struct Level;

#[java_object]
impl Level {
    /// `None` outside of a world.
    pub fn get() -> Option<Self> {
        Minecraft::get_instance().level()
    }

    /// The entity with an id, if it still exists.
    pub fn entity(&self, id: i32) -> Option<Entity> {
        self.get_entity(id)
    }

    /// The identifier of the dimension, like `minecraft:overworld`.
    pub fn dimension(&self) -> String {
        self.dimension().identifier().to_string()
    }

    pub fn players(&self) -> Vec<Entity> {
        self.players()
    }
}

/// The first block between two points, whatever fluids are there too. Some blocks have
/// another shape for some entities.
pub fn clip<'local>(
    env: &mut Env<'local>,
    entity: &minecraft::world::entity::Entity,
    from: &Vec3,
    to: &Vec3,
    shapes: Shapes,
) -> Result<BlockHitResult<'local>> {
    let shapes = shapes.into_java(env)?;
    let fluids = ClipContext_Fluid::none(env)?;
    let context =
        ClipContext::new_vec3_vec3_block_fluid_entity(env, from, to, &shapes, &fluids, entity)?;
    let level = entity.level(env)?;
    Ok(AsRef::<BlockGetter>::as_ref(&level).clip(env, &context)?)
}

pub fn is_miss(env: &mut Env, hit: &HitResult) -> Result<bool> {
    let (kind, miss) = (hit.get_type(env)?, HitResult_Type::miss(env)?);
    Ok(env.is_same_object(&kind, &miss)?)
}

/// Where a ray hits an entity.
#[derive(Debug, Clone, Copy)]
pub struct EntityHit<'a> {
    pub entity: &'a Entity,
    pub point: DVec3,
}

/// The first of `entities` that someone at `eyes` sees when looking at `rotation`, at most
/// `range` away and whatever blocks are in between. Minecraft's
/// `ProjectileUtil.getEntityHitResult`.
pub fn entity_in_crosshair<'a>(
    entities: impl IntoIterator<Item = &'a Entity>,
    eyes: DVec3,
    rotation: Rotation,
    range: f64,
) -> Option<EntityHit<'a>> {
    let to = eyes + rotation.direction_vector() * range;
    let mut nearest = range * range;
    let mut hit = None;
    for entity in entities.into_iter().filter(|entity| entity.is_pickable()) {
        let hitbox = entity.hitbox();
        let clipped = hitbox.clip(eyes, to);
        if hitbox.contains(eyes) {
            if entity.is_pickable_from_inside() {
                let point = clipped.unwrap_or(eyes);
                hit = Some(EntityHit { entity, point });
                nearest = 0.0;
            }
            continue;
        }
        let Some(point) = clipped else {
            continue;
        };
        let distance = eyes.distance_squared(point);
        if distance >= nearest && nearest != 0.0 {
            continue;
        }
        if !entity.shares_vehicle() {
            nearest = distance;
        } else if nearest != 0.0 {
            continue;
        }
        hit = Some(EntityHit { entity, point });
    }
    hit
}
