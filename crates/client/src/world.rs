//! What modules ask the game while they decide.
//!
//! Events carry what most handlers need. Fighting takes more: which rotation to check for
//! walls depends on what the checks before it said. So the game's side answers questions as
//! a [`World`], which handlers reach with [`WorldCtx`]. Asking changes nothing; what the
//! player shall do is an [action](crate::action).

use std::fmt;
use std::sync::{Arc, OnceLock};

use module::events::{Ctx, EventBus};
use parking_lot::Mutex;

use crate::aabb::Aabb;
use crate::item::Hand;
use crate::target::EntityStatus;
use crate::weapon::Weapons;
use crate::{DVec3, PlayerView, Rotation};

/// What of the blocks is in the way of a ray.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shapes {
    /// What the game draws an outline around, and the player clicks on.
    Outline,
    /// What entities collide with, and cannot see through.
    Collider,
}

/// The world around the player.
pub trait World: fmt::Debug + Send + Sync {
    /// `None` outside of a world.
    fn player(&self) -> Option<LocalPlayer>;

    /// What the player could attack with.
    fn weapons(&self) -> Weapons;

    /// The entities whose hitboxes are at most `distance` away from the eyes of the player.
    fn entities(&self, distance: f64) -> Vec<Entity>;

    /// The entity with an id, if it still exists.
    fn entity(&self, id: i32) -> Option<Entity>;

    /// Where the player with this name is.
    fn find_player(&self, name: &str) -> Option<DVec3>;

    /// Whether no block is between two points.
    fn is_free(&self, from: DVec3, to: DVec3, shapes: Shapes) -> bool;

    /// Whether a block takes up space in the box.
    fn collides(&self, aabb: &Aabb) -> bool;

    /// Where an entity, which may be the player, probably is `ticks` ticks from now.
    fn position_in(&self, entity: i32, ticks: u32) -> Option<DVec3>;

    /// After how many ticks the player lands without jumping again, if `motion` pushes it
    /// first. `None` if that takes more than `ticks`.
    fn landing(&self, motion: DVec3, ticks: u32) -> Option<u32>;

    /// Whether an entity holds a shield (or something like it) against the player's hits.
    fn blocks_hits(&self, entity: i32) -> bool;
}

/// The kinds of weapons, and of tools that can be used as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeaponKind {
    Sword,
    Axe,
    Mace,
    Spear,
    Pickaxe,
    Shovel,
    Hoe,
    /// Everything else, and no item at all.
    #[default]
    Other,
}

/// The item in the main hand, as something to attack with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weapon {
    pub kind: WeaponKind,
    /// Whether the hand is empty.
    pub empty: bool,
    pub has_knockback: bool,
    pub has_custom_name: bool,
    /// Whether the game lets the player attack with it now.
    pub usable: bool,
    /// Whether the game does not right after an attack.
    pub needs_charge: bool,
    /// Whether a hit now is the smash attack of a mace.
    pub smashes: bool,
    /// Whether it can be used to block hits.
    pub blocks: bool,
    pub range: AttackRange,
}

/// How close to the eyes of the player an attack has to hit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackRange {
    pub min: f64,
    pub max: f64,
    /// By how much a hit may be outside of the range.
    pub margin: f64,
}

/// What the crosshair of the game is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Crosshair {
    /// The game has not looked yet, or a block without anything to click on.
    #[default]
    Unknown,
    Entity,
    Block,
    /// Nothing within reach.
    Miss,
}

/// The local player, as someone who fights.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LocalPlayer {
    /// The id of the entity.
    pub id: i32,
    /// The camera's rotation, whatever modules made of it for the server.
    pub view: PlayerView,
    /// Between the feet.
    pub position: DVec3,
    /// Where it was a tick ago.
    pub last_position: DVec3,
    pub hitbox: Aabb,
    /// Blocks per tick.
    pub velocity: DVec3,
    pub dead: bool,
    pub spectator: bool,

    pub on_ground: bool,
    pub in_water: bool,
    /// Whether it swims with its whole body, not just stands or floats in the water.
    pub swimming: bool,
    pub in_vehicle: bool,
    /// Whether a wall stopped the player in the last tick.
    pub collides_horizontally: bool,
    pub sprinting: bool,
    pub gliding: bool,
    /// Whether the player jumps as soon as it is on the ground.
    pub jumping: bool,
    pub fall_distance: f64,
    /// Whether nothing but the ground and the sprint stands against critical hits.
    pub can_crit: bool,

    /// How far the player reaches entities.
    pub entity_range: f64,
    pub weapon: Weapon,
    /// The ticks from one attack to the next with full damage.
    pub attack_delay: f32,
    /// Whether attacks have that cooldown at all.
    pub has_cooldown: bool,
    /// For how many ticks the player cannot attack after hitting nothing.
    pub miss_time: u32,
    pub crosshair: Crosshair,
    /// Whether the player breaks a block.
    pub breaking: bool,

    /// Whether the player uses an item: eats, blocks, ...
    pub uses_item: bool,
    pub blocking: bool,
    /// The first hand with an item that blocks hits.
    pub blocking_hand: Option<Hand>,
    /// The slot that the user selected.
    pub selected_slot: usize,

    /// Whether the user holds the key or button for it down.
    pub attack_key: bool,
    pub use_key: bool,
    /// Whether the survival inventory is on the screen.
    pub inventory_open: bool,
    /// Whether a chest is on the screen.
    pub chest_open: bool,
}

impl LocalPlayer {
    /// Where the game shows it between two ticks.
    pub fn position_at(&self, partial_ticks: f32) -> DVec3 {
        self.last_position.lerp(self.position, partial_ticks.into())
    }
}

/// Another entity than the local player.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Entity {
    pub id: i32,
    pub status: EntityStatus,
    /// Between the feet.
    pub position: DVec3,
    /// Where it was a tick ago.
    pub last_position: DVec3,
    pub eyes: DVec3,
    pub rotation: Rotation,
    pub hitbox: Aabb,
    /// Whether the crosshair can be on it.
    pub pickable: bool,
    /// The same for someone who is inside of it.
    pub pickable_from_inside: bool,
    /// Whether it rides on what the player rides on.
    pub shares_vehicle: bool,
    /// What the server shows, if that is something else than the game's health.
    pub health: f32,
    pub max_health: f32,
    /// Health that hits take first, and that does not come back.
    pub absorption: f32,
    pub hurt_time: u32,
    /// How many ticks it has existed for.
    pub age: u32,
}

impl Entity {
    /// Where the game shows it between two ticks.
    pub fn position_at(&self, partial_ticks: f32) -> DVec3 {
        if self.age == 0 {
            return self.position;
        }
        self.last_position.lerp(self.position, partial_ticks.into())
    }

    pub fn height(&self) -> f64 {
        self.hitbox.size().y
    }
}

/// Where a ray hits an entity.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    for entity in entities.into_iter().filter(|entity| entity.pickable) {
        let clipped = entity.hitbox.clip(eyes, to);
        if entity.hitbox.contains(eyes) {
            if entity.pickable_from_inside {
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
        if !entity.shares_vehicle {
            nearest = distance;
        } else if nearest != 0.0 {
            continue;
        }
        hit = Some(EntityHit { entity, point });
    }
    hit
}

/// The [`World`] of a client. There is none before the game has [set](Self::set) it.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::set_world), and handlers reach it with [`WorldCtx`].
#[derive(Debug, Clone, Default)]
pub struct WorldAccess(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    world: OnceLock<Box<dyn World>>,
    /// The player as it was when someone asked last in this tick.
    player: Mutex<Option<LocalPlayer>>,
}

impl WorldAccess {
    /// Sets the world, once and for all: it stands for whatever world the player is in.
    pub fn set(&self, world: impl World + 'static) {
        assert!(
            self.0.world.set(Box::new(world)).is_ok(),
            "the world is set"
        );
    }

    /// The player as it is right now. [`player`](World::player) is much faster, but does not
    /// see what happened since it was first asked in the tick: the player moved, or a module
    /// changed the item in its hand.
    pub fn player_now(&self) -> Option<LocalPlayer> {
        let player = self.0.world.get()?.player();
        *self.0.player.lock() = player;
        player
    }

    /// Makes the next one who asks for the player look again.
    pub(crate) fn forget_player(&self) {
        *self.0.player.lock() = None;
    }
}

impl World for WorldAccess {
    /// Read from the game once a tick, so that even
    /// [`running`](module::events::EventListener::running) can ask for it; see
    /// [`player_now`](WorldAccess::player_now).
    fn player(&self) -> Option<LocalPlayer> {
        let player = *self.0.player.lock();
        player.or_else(|| self.player_now())
    }

    fn weapons(&self) -> Weapons {
        self.0
            .world
            .get()
            .map_or_else(Weapons::default, |world| world.weapons())
    }

    fn entities(&self, distance: f64) -> Vec<Entity> {
        self.0
            .world
            .get()
            .map_or_else(Vec::new, |world| world.entities(distance))
    }

    fn entity(&self, id: i32) -> Option<Entity> {
        self.0.world.get()?.entity(id)
    }

    fn find_player(&self, name: &str) -> Option<DVec3> {
        self.0.world.get()?.find_player(name)
    }

    fn is_free(&self, from: DVec3, to: DVec3, shapes: Shapes) -> bool {
        self.0
            .world
            .get()
            .is_none_or(|world| world.is_free(from, to, shapes))
    }

    fn collides(&self, aabb: &Aabb) -> bool {
        self.0.world.get().is_some_and(|world| world.collides(aabb))
    }

    fn position_in(&self, entity: i32, ticks: u32) -> Option<DVec3> {
        self.0.world.get()?.position_in(entity, ticks)
    }

    fn landing(&self, motion: DVec3, ticks: u32) -> Option<u32> {
        self.0.world.get()?.landing(motion, ticks)
    }

    fn blocks_hits(&self, entity: i32) -> bool {
        self.0
            .world
            .get()
            .is_some_and(|world| world.blocks_hits(entity))
    }
}

/// Asks the game from a handler, or from the condition for handlers to run:
///
/// ```
/// use client::world::{World, WorldCtx};
/// use module::configuration::{self, Config};
/// use module::events::EventBus;
///
/// #[derive(Config, Debug)]
/// #[config(running = Self::can_run)]
/// struct Boost {
///     while_swimming: bool,
/// }
///
/// impl Boost {
///     fn can_run(&self, bus: &EventBus) -> bool {
///         self.while_swimming || bus.world().player().is_some_and(|it| !it.swimming)
///     }
/// }
/// ```
pub trait WorldCtx {
    fn world(&self) -> WorldAccess;
}

impl<T: 'static> WorldCtx for Ctx<'_, T> {
    fn world(&self) -> WorldAccess {
        self.bus().shared()
    }
}

impl WorldCtx for EventBus {
    fn world(&self) -> WorldAccess {
        self.shared()
    }
}
