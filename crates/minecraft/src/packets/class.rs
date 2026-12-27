//! The game's packets as the classes of [`client::packet`], and back.

use client::Rotation;
use client::packet::{self, OtherPacket, RawPacket};
use patchit::jni::objects::JIntArray;
use patchit::jni::refs::Global;
use patchit::{Env, Error, Result};

use super::value::Value;
use crate::java::JavaIntList;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::common::{
    ClientboundKeepAlivePacket, ClientboundPingPacket, ServerboundKeepAlivePacket,
    ServerboundPongPacket,
};
use crate::net::minecraft::network::protocol::game::*;
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::entity::player::Abilities;

/// Enough for the objects of any packet.
const OBJECTS: usize = 32;

type Raw = Global<Packet<'static>>;

/// Reads a packet of the game.
pub fn read(env: &mut Env, packet: &Packet) -> Result<packet::Packet> {
    env.with_local_frame(OBJECTS, |env| {
        let name = name(env, packet)?;
        if let Some(read) = read_plain(env, packet, &name)? {
            return Ok(read);
        }
        if let Some(read) = read_special(env, packet, &name)? {
            return Ok(read);
        }
        let raw = raw(env, packet)?;
        Ok(packet::Packet::Other(OtherPacket { name, raw }))
    })
}

/// Makes a packet of the game.
pub fn write<'local>(env: &mut Env<'local>, packet: &packet::Packet) -> Result<Packet<'local>> {
    match write_plain(env, packet)? {
        Some(written) => Ok(written),
        None => write_special(env, packet),
    }
}

/// The name of the class, without its package. Some packets have classes in a class.
fn name(env: &mut Env, packet: &Packet) -> Result<String> {
    let class = env.get_object_class(packet)?.get_name(env)?;
    let class = class.try_to_string(env)?;
    let name = class.rsplit('.').next().unwrap_or(&class);
    Ok(name.split('$').next().unwrap_or(name).to_owned())
}

fn raw(env: &mut Env, packet: &Packet) -> Result<RawPacket> {
    let raw: Raw = env.new_global_ref(packet)?;
    Ok(RawPacket::new(raw))
}

/// The packet of the game that a [`RawPacket`] is.
fn original<'local>(env: &mut Env<'local>, raw: &RawPacket) -> Result<Packet<'local>> {
    let raw = raw
        .downcast_ref::<Raw>()
        .ok_or_else(|| Error::msg("not a packet of the game"))?;
    Ok(env.new_local_ref(raw)?)
}

/// The packets that only have fields, in the order of the constructor.
macro_rules! plain {
    ($($class:ident::$new:ident { $($field:ident = $getter:ident),* })*) => {
        fn read_plain(
            env: &mut Env,
            packet: &Packet,
            name: &str,
        ) -> Result<Option<packet::Packet>> {
            match name {
                $(stringify!($class) => {
                    #[allow(unused_variables)]
                    let packet = env.as_cast::<$class>(packet)?;
                    $(let $field = {
                        let java = packet.$getter(env)?;
                        Value::read(env, java)?
                    };)*
                    Ok(Some(packet::$class { $($field),* }.into()))
                })*
                _ => Ok(None),
            }
        }

        fn write_plain<'local>(
            env: &mut Env<'local>,
            packet: &packet::Packet,
        ) -> Result<Option<Packet<'local>>> {
            Ok(Some(match packet {
                $(packet::Packet::$class(packet::$class { $($field),* }) => {
                    $(let $field = $field.write(env)?;)*
                    $class::$new(env, $($field),*)?.into()
                })*
                _ => return Ok(None),
            }))
        }
    };
}

plain! {
    ClientboundBlockChangedAckPacket::new_int { sequence = sequence }
    ClientboundBlockDestructionPacket::new_int_block_pos_int {
        id = get_id, block = get_pos, progress = get_progress
    }
    ClientboundContainerClosePacket::new_int { container_id = get_container_id }
    ClientboundContainerSetDataPacket::new_int_int_int {
        container_id = get_container_id, id = get_id, value = get_value
    }
    ClientboundHurtAnimationPacket::new_int_float { entity = id, yaw = yaw }
    ClientboundKeepAlivePacket::new_long { id = get_id }
    ClientboundLevelEventPacket::new_int_block_pos_int_bool {
        event = get_type, block = get_pos, data = get_data, global = is_global_event
    }
    ClientboundMoveVehiclePacket::new { moving_to = moving_to }
    ClientboundPingPacket::new_int { id = get_id }
    ClientboundPlayerPositionPacket::new { id = id, change = change, relatives = relatives }
    ClientboundPlayerRotationPacket::new {
        yaw = y_rot, relative_yaw = relative_y, pitch = x_rot, relative_pitch = relative_x
    }
    ClientboundSetEntityMotionPacket::new_int_vec3 { entity = id, movement = movement }
    ClientboundSetExperiencePacket::new_float_int_int {
        progress = get_experience_progress, total = get_total_experience,
        level = get_experience_level
    }
    ClientboundSetHealthPacket::new_float_int_float {
        health = get_health, food = get_food, saturation = get_saturation
    }
    ClientboundSetHeldSlotPacket::new { slot = slot }
    ClientboundTakeItemEntityPacket::new_int_int_int {
        item = get_item_id, collector = get_player_id, amount = get_amount
    }
    ClientboundTeleportEntityPacket::new {
        entity = id, change = change, relatives = relatives, on_ground = on_ground
    }
    ClientboundTickingStatePacket::new_float_bool { tick_rate = tick_rate, frozen = is_frozen }
    ServerboundAcceptTeleportationPacket::new {
        id = id, x = x, y = y, z = z, yaw = y_rot, pitch = x_rot
    }
    ServerboundAttackPacket::new { entity = entity_id }
    ServerboundChatCommandPacket::new_string { command = command }
    ServerboundClientCommandPacket::new_action { action = get_action }
    ServerboundClientTickEndPacket::new {}
    ServerboundCommandSuggestionPacket::new { id = id, command = command }
    ServerboundContainerButtonClickPacket::new {
        container_id = container_id, button_id = button_id
    }
    ServerboundContainerClosePacket::new_int { container_id = get_container_id }
    ServerboundContainerSlotStateChangedPacket::new_int_int_bool {
        slot_id = slot_id, container_id = container_id, enabled = new_state
    }
    ServerboundInteractPacket::new {
        entity = entity_id, hand = hand, location = location, sneaking = using_secondary_action
    }
    ServerboundKeepAlivePacket::new_long { id = get_id }
    ServerboundMoveVehiclePacket::new { moving_to = moving_to, on_ground = on_ground }
    ServerboundPaddleBoatPacket::new_bool_bool { left = get_left, right = get_right }
    ServerboundPickItemFromBlockPacket::new { block = pos, include_data = include_data }
    ServerboundPickItemFromEntityPacket::new { entity = id, include_data = include_data }
    ServerboundPlayerActionPacket::new_action_block_pos_direction_int {
        action = get_action, block = get_pos, side = get_direction, sequence = get_sequence
    }
    ServerboundPlayerInputPacket::new { input = input }
    ServerboundPlayerLoadedPacket::new {}
    ServerboundPongPacket::new_int { id = get_id }
    ServerboundPunchPacket::new {}
    ServerboundRenameItemPacket::new_string { name = get_name }
    ServerboundSelectBundleItemPacket::new_int_int {
        slot_id = slot_id, selected_item = selected_item_index
    }
    ServerboundSelectTradePacket::new_int { item = get_item }
    ServerboundSetCarriedItemPacket::new_int { slot = get_slot }
    ServerboundUseItemOnPacket::new { hand = hand, hit = hit_result, sequence = sequence }
    ServerboundUseItemPacket::new {
        hand = hand, sequence = sequence, yaw = y_rot, pitch = x_rot
    }
}

/// The packets that need more than that.
fn read_special(env: &mut Env, packet: &Packet, name: &str) -> Result<Option<packet::Packet>> {
    Ok(Some(match name {
        "ClientboundAnimatePacket" => {
            let packet = env.as_cast::<ClientboundAnimatePacket>(packet)?;
            packet::ClientboundAnimatePacket {
                entity: packet.get_id(env)?,
                action: packet.get_action(env)?,
            }
            .into()
        }
        "ClientboundDamageEventPacket" => {
            let rest = raw(env, packet)?;
            let packet = env.as_cast::<ClientboundDamageEventPacket>(packet)?;
            let source_position = packet.source_position(env)?;
            packet::ClientboundDamageEventPacket {
                entity: packet.entity_id(env)?,
                source_cause: packet.source_cause_id(env)?,
                source_direct: packet.source_direct_id(env)?,
                source_position: Value::read(env, source_position)?,
                rest,
            }
            .into()
        }
        "ClientboundEntityEventPacket" => {
            let packet = env.as_cast::<ClientboundEntityEventPacket>(packet)?;
            packet::ClientboundEntityEventPacket {
                entity: packet.entity_id(env)?,
                event: packet.get_event_id(env)?,
            }
            .into()
        }
        "ClientboundExplodePacket" => {
            let rest = raw(env, packet)?;
            let packet = env.as_cast::<ClientboundExplodePacket>(packet)?;
            let (center, knockback) = (packet.center(env)?, packet.player_knockback(env)?);
            packet::ClientboundExplodePacket {
                center: Value::read(env, center)?,
                radius: packet.radius(env)?,
                block_count: packet.block_count(env)?,
                player_knockback: Value::read(env, knockback)?,
                play_sound: packet.play_sound(env)?,
                rest,
            }
            .into()
        }
        "ClientboundPlayerAbilitiesPacket" => {
            let packet = env.as_cast::<ClientboundPlayerAbilitiesPacket>(packet)?;
            packet::ClientboundPlayerAbilitiesPacket {
                invulnerable: packet.is_invulnerable(env)?,
                flying: packet.is_flying(env)?,
                can_fly: packet.can_fly(env)?,
                instant_build: packet.can_instabuild(env)?,
                flying_speed: packet.get_flying_speed(env)?,
                walking_speed: packet.get_walking_speed(env)?,
            }
            .into()
        }
        "ClientboundRemoveEntitiesPacket" => {
            let packet = env.as_cast::<ClientboundRemoveEntitiesPacket>(packet)?;
            let ids = packet.entity_ids(env)?;
            let ids = env.cast_local::<JavaIntList>(ids)?.to_int_array(env)?;
            let mut entities = vec![0; ids.len(env)?];
            ids.get_region(env, 0, &mut entities)?;
            packet::ClientboundRemoveEntitiesPacket { entities }.into()
        }
        "ClientboundSetTimePacket" => {
            let rest = raw(env, packet)?;
            let packet = env.as_cast::<ClientboundSetTimePacket>(packet)?;
            let game_time = packet.game_time(env)?;
            packet::ClientboundSetTimePacket { game_time, rest }.into()
        }
        "ServerboundChatPacket" => {
            let rest = raw(env, packet)?;
            let packet = env.as_cast::<ServerboundChatPacket>(packet)?;
            let message = packet.message(env)?.try_to_string(env)?;
            packet::ServerboundChatPacket { message, rest }.into()
        }
        "ServerboundMovePlayerPacket" => {
            let packet = env.as_cast::<ServerboundMovePlayerPacket>(packet)?;
            let position = if packet.has_position(env)? {
                let (x, y, z) = (packet.x(env)?, packet.y(env)?, packet.z(env)?);
                Some(client::DVec3::new(x, y, z))
            } else {
                None
            };
            let rotation = if packet.has_rotation(env)? {
                Some(Rotation::new(packet.y_rot(env)?, packet.x_rot(env)?))
            } else {
                None
            };
            packet::ServerboundMovePlayerPacket {
                position,
                rotation,
                on_ground: packet.is_on_ground(env)?,
                horizontal_collision: packet.horizontal_collision(env)?,
            }
            .into()
        }
        "ServerboundPlayerAbilitiesPacket" => {
            let packet = env.as_cast::<ServerboundPlayerAbilitiesPacket>(packet)?;
            let flying = packet.is_flying(env)?;
            packet::ServerboundPlayerAbilitiesPacket { flying }.into()
        }
        "ServerboundPlayerCommandPacket" => {
            let packet = env.as_cast::<ServerboundPlayerCommandPacket>(packet)?;
            let action = packet.get_action(env)?;
            packet::ServerboundPlayerCommandPacket {
                entity: packet.get_id(env)?,
                action: Value::read(env, action)?,
                data: packet.get_data(env)?,
            }
            .into()
        }
        _ => return Ok(None),
    }))
}

fn write_special<'local>(env: &mut Env<'local>, packet: &packet::Packet) -> Result<Packet<'local>> {
    Ok(match packet {
        packet::Packet::ClientboundAnimatePacket(packet) => {
            let entity = entity(env, packet.entity)?;
            ClientboundAnimatePacket::new_entity_int(env, &entity, packet.action)?.into()
        }
        packet::Packet::ClientboundDamageEventPacket(packet) => {
            let rest = original(env, &packet.rest)?;
            let rest = env.cast_local::<ClientboundDamageEventPacket>(rest)?;
            let kind = rest.source_type(env)?;
            let position = packet.source_position.write(env)?;
            ClientboundDamageEventPacket::new_int_holder_int_int_optional(
                env,
                packet.entity,
                &kind,
                packet.source_cause,
                packet.source_direct,
                &position,
            )?
            .into()
        }
        packet::Packet::ClientboundEntityEventPacket(packet) => {
            let entity = entity(env, packet.entity)?;
            ClientboundEntityEventPacket::new_entity_byte(env, &entity, packet.event)?.into()
        }
        packet::Packet::ClientboundExplodePacket(packet) => {
            let rest = original(env, &packet.rest)?;
            let rest = env.cast_local::<ClientboundExplodePacket>(rest)?;
            let (particle, sound) = (rest.explosion_particle(env)?, rest.explosion_sound(env)?);
            let block_particles = rest.block_particles(env)?;
            let center = packet.center.write(env)?;
            let knockback = packet.player_knockback.write(env)?;
            ClientboundExplodePacket::new(
                env,
                &center,
                packet.radius,
                packet.block_count,
                &knockback,
                &particle,
                &sound,
                &block_particles,
                packet.play_sound,
            )?
            .into()
        }
        packet::Packet::ClientboundPlayerAbilitiesPacket(packet) => {
            let abilities = Abilities::new(env)?;
            abilities.set_invulnerable(env, packet.invulnerable)?;
            abilities.set_flying(env, packet.flying)?;
            abilities.set_mayfly(env, packet.can_fly)?;
            abilities.set_instabuild(env, packet.instant_build)?;
            abilities.set_flying_speed(env, packet.flying_speed)?;
            abilities.set_walking_speed(env, packet.walking_speed)?;
            ClientboundPlayerAbilitiesPacket::new_abilities(env, &abilities)?.into()
        }
        packet::Packet::ClientboundRemoveEntitiesPacket(packet) => {
            let ids = JIntArray::new(env, packet.entities.len())?;
            ids.set_region(env, 0, &packet.entities)?;
            ClientboundRemoveEntitiesPacket::new_int_array(env, &ids)?.into()
        }
        packet::Packet::ClientboundSetTimePacket(packet) => {
            let rest = original(env, &packet.rest)?;
            let rest = env.cast_local::<ClientboundSetTimePacket>(rest)?;
            let clocks = rest.clock_updates(env)?;
            ClientboundSetTimePacket::new(env, packet.game_time, &clocks)?.into()
        }
        packet::Packet::ServerboundChatPacket(packet) => {
            let rest = original(env, &packet.rest)?;
            let rest = env.cast_local::<ServerboundChatPacket>(rest)?;
            let (time, salt) = (rest.time_stamp(env)?, rest.salt(env)?);
            let (signature, seen) = (rest.signature(env)?, rest.last_seen_messages(env)?);
            let message = packet.message.write(env)?;
            ServerboundChatPacket::new(env, &message, &time, salt, &signature, &seen)?.into()
        }
        packet::Packet::ServerboundMovePlayerPacket(packet) => write_movement(env, packet)?,
        packet::Packet::ServerboundPlayerAbilitiesPacket(packet) => {
            let abilities = Abilities::new(env)?;
            abilities.set_flying(env, packet.flying)?;
            ServerboundPlayerAbilitiesPacket::new_abilities(env, &abilities)?.into()
        }
        packet::Packet::ServerboundPlayerCommandPacket(packet) => {
            let entity = entity(env, packet.entity)?;
            let action = packet.action.write(env)?;
            ServerboundPlayerCommandPacket::new_entity_action_int(
                env,
                &entity,
                &action,
                packet.data,
            )?
            .into()
        }
        packet::Packet::Other(packet) => original(env, &packet.raw)?,
        packet => return Err(Error::msg(format!("cannot make a {}", packet.name()))),
    })
}

fn write_movement<'local>(
    env: &mut Env<'local>,
    packet: &packet::ServerboundMovePlayerPacket,
) -> Result<Packet<'local>> {
    let (on_ground, collides) = (packet.on_ground, packet.horizontal_collision);
    Ok(match (packet.position, packet.rotation) {
        (None, None) => {
            ServerboundMovePlayerPacket_StatusOnly::new(env, on_ground, collides)?.into()
        }
        (Some(position), None) => {
            let position = position.write(env)?;
            ServerboundMovePlayerPacket_Pos::new_vec3_bool_bool(
                env, &position, on_ground, collides,
            )?
            .into()
        }
        (None, Some(Rotation { yaw, pitch })) => {
            ServerboundMovePlayerPacket_Rot::new(env, yaw, pitch, on_ground, collides)?.into()
        }
        (Some(position), Some(Rotation { yaw, pitch })) => {
            let position = position.write(env)?;
            ServerboundMovePlayerPacket_PosRot::new_vec3_float_float_bool_bool(
                env, &position, yaw, pitch, on_ground, collides,
            )?
            .into()
        }
    })
}

/// The entity with this id, for packets the game only makes from entities.
fn entity<'local>(env: &mut Env<'local>, id: i32) -> Result<Entity<'local>> {
    let level = Minecraft::get_instance(env)?.level(env)?;
    if !level.is_null() {
        let entity = level.get_entity(env, id)?;
        if !entity.is_null() {
            return Ok(entity);
        }
    }
    Err(Error::msg(format!("no entity has the id {id}")))
}
