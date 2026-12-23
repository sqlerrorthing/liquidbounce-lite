//! What decides whether an entity is a target for modules.

use client::Client;
use client::modules::client::Targets;
use client::target::{EntityStatus, TargetCategory};
use patchit::jni::refs::Reference;
use patchit::{Env, Result};

use crate::camera;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::world::entity::ambient::Bat;
use crate::net::minecraft::world::entity::animal::allay::Allay;
use crate::net::minecraft::world::entity::animal::fish::WaterAnimal;
use crate::net::minecraft::world::entity::decoration::ArmorStand;
use crate::net::minecraft::world::entity::monster::Enemy;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{
    AgeableMob, Attackable, Entity, EntityType, LivingEntity, MobCategory, NeutralMob,
};

pub fn entity_status<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    player: &LocalPlayer<'local>,
) -> Result<EntityStatus> {
    let own = env.is_same_object(entity, player)?
        || entity.has_passenger_entity(env, AsRef::<Entity>::as_ref(player))?;
    let camera = Minecraft::get_instance(env)?
        .options(env)?
        .get_camera_type(env)?;
    let kind = entity.get_type(env)?;
    let kind = EntityType::get_key(env, &kind)?.to_string(env)?.to_string();
    let living = is::<LivingEntity>(env, entity)?;
    let sleeping = match living && is::<Player>(env, entity)? {
        true => {
            let entity = env.new_local_ref(entity)?;
            env.cast_local::<LivingEntity>(entity)?.is_sleeping(env)?
        }
        false => false,
    };
    let level = Minecraft::get_instance(env)?.level(env)?;
    let border = level.get_world_border(env)?;
    let position = entity.block_position(env)?;
    Ok(EntityStatus {
        kind,
        category: category(env, entity)?,
        own,
        own_visible: !camera.is_first_person(env)? || camera::is_free(),
        living,
        alive: entity.is_alive(env)?,
        invisible: entity.is_invisible(env)?,
        sleeping,
        attackable: is::<Attackable>(env, entity)?
            && border.is_within_bounds_block_pos(env, &position)?,
    })
}

fn category(env: &mut Env, entity: &Entity) -> Result<Option<TargetCategory>> {
    let category = entity.get_type(env)?.get_category(env)?;
    let monster = MobCategory::monster(env)?;
    if env.is_same_object(&category, &monster)? {
        return Ok(Some(TargetCategory::Hostile));
    }
    let water = [
        MobCategory::water_creature(env)?,
        MobCategory::underground_water_creature(env)?,
        MobCategory::water_ambient(env)?,
        MobCategory::axolotls(env)?,
    ];
    for known in &water {
        if env.is_same_object(&category, known)? {
            return Ok(Some(TargetCategory::WaterCreature));
        }
    }
    Ok(if is::<Player>(env, entity)? {
        Some(TargetCategory::Players)
    } else if is::<ArmorStand>(env, entity)? {
        Some(TargetCategory::ArmorStand)
    } else if is::<Enemy>(env, entity)? {
        Some(TargetCategory::Hostile)
    } else if is::<WaterAnimal>(env, entity)? {
        Some(TargetCategory::WaterCreature)
    } else if is::<AgeableMob>(env, entity)? || is::<Bat>(env, entity)? || is::<Allay>(env, entity)?
    {
        Some(TargetCategory::Passive)
    } else if is::<NeutralMob>(env, entity)? {
        Some(TargetCategory::Angerable)
    } else {
        None
    })
}

/// Whether modules that fight would fight this entity.
pub fn is_enemy<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    player: &LocalPlayer<'local>,
) -> Result<bool> {
    let status = entity_status(env, entity, player)?;
    Ok(Client::get()
        .modules()
        .is_running_and(|targets: &Targets| targets.combat.contains(&status)))
}

/// Whether an object of the game is a `T`.
pub fn is<T: Reference>(env: &mut Env, object: &Entity) -> Result<bool> {
    Ok(!object.is_null() && env.as_cast::<T>(object).is_ok())
}
