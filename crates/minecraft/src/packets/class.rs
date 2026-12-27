//! The game's packets as the classes of [`client::packet`], and back.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use client::packet::data::{RawObject, VecDelta};
use client::packet::{self, OtherPacket};
use client::{DVec3, Rotation};
use patchit::jni::objects::JObject;
use patchit::{Env, Error, Result};

use super::codec::{self, Codec, Raw};
use super::generated;
use crate::net::minecraft::network::Connection;
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::game::{self, *};
use crate::player::vec3;

/// Enough for the objects of most packets.
const OBJECTS: usize = 32;

/// Reads a packet of the game. One that cannot be read is kept as it is.
pub fn read(env: &mut Env, packet: &Packet) -> Result<packet::Packet> {
    let class = env.with_local_frame(OBJECTS, |env| {
        let class = env.get_object_class(packet)?.get_name(env)?;
        Ok::<_, Error>(class.try_to_string(env)?)
    })?;
    match read_known(env, packet, &class) {
        Ok(Some(read)) => return Ok(read),
        Ok(None) => {}
        Err(error) => {
            // It is thrown again otherwise, by the next call.
            env.exception_clear();
            // Once for a class: some packets come many times a second.
            static TOLD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
            let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
            if told.insert(class.clone()) {
                eprintln!("[liquidbounce] cannot read a {class}: {error}");
            }
        }
    }
    let name = class.rsplit('.').next().unwrap_or(&class);
    Ok(packet::Packet::Other(OtherPacket {
        name: name.to_owned(),
        raw: raw(env, packet)?,
    }))
}

/// `None` if there is no class for it, as for the packets of mods.
fn read_known(env: &mut Env, packet: &Packet, class: &str) -> Result<Option<packet::Packet>> {
    env.with_local_frame(OBJECTS, |env| {
        let java: JObject = env.new_local_ref(packet)?.into();
        if let Ok(packet) = env.as_cast::<ServerboundMovePlayerPacket>(&java) {
            return Ok(Some(read_movement(env, &packet)?.into()));
        }
        if let Ok(packet) = env.as_cast::<ClientboundMoveEntityPacket>(&java) {
            return Ok(Some(read_entity_movement(env, &packet)?.into()));
        }
        generated::read_packet(env, class, java)
    })
}

/// A packet that is only kept as it is.
pub fn raw(env: &mut Env, packet: &Packet) -> Result<RawObject> {
    let java = env.new_local_ref(packet)?;
    Raw::read(env, java.into())
}

/// Makes a packet of the game for a connection.
pub fn write<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    packet: &packet::Packet,
) -> Result<Packet<'local>> {
    let written = codec::for_connection(env, connection, |env| write_object(env, packet))?;
    Ok(env.cast_local::<Packet>(written)?)
}

pub fn write_object<'local>(
    env: &mut Env<'local>,
    packet: &packet::Packet,
) -> Result<JObject<'local>> {
    Ok(match packet {
        packet::Packet::ServerboundMovePlayerPacket(packet) => write_movement(env, packet)?,
        packet::Packet::ClientboundMoveEntityPacket(packet) => write_entity_movement(env, packet)?,
        packet::Packet::Other(packet) => Raw::write(env, &packet.raw)?,
        packet => generated::write_packet(env, packet)?.unwrap_or_default(),
    })
}

fn read_movement(
    env: &mut Env,
    java: &ServerboundMovePlayerPacket,
) -> Result<packet::ServerboundMovePlayerPacket> {
    let position = match java.has_pos(env)? {
        true => Some(DVec3::new(java.x(env)?, java.y(env)?, java.z(env)?)),
        false => None,
    };
    let rotation = match java.has_rot(env)? {
        true => Some(Rotation::new(java.y_rot(env)?, java.x_rot(env)?)),
        false => None,
    };
    Ok(packet::ServerboundMovePlayerPacket {
        position,
        rotation,
        on_ground: java.is_on_ground(env)?,
        horizontal_collision: java.horizontal_collision(env)?,
    })
}

fn write_movement<'local>(
    env: &mut Env<'local>,
    packet: &packet::ServerboundMovePlayerPacket,
) -> Result<JObject<'local>> {
    let (on_ground, collides) = (packet.on_ground, packet.horizontal_collision);
    Ok(match (packet.position, packet.rotation) {
        (None, None) => {
            ServerboundMovePlayerPacket_StatusOnly::new(env, on_ground, collides)?.into()
        }
        (Some(position), None) => {
            let position = vec3(env, position)?;
            ServerboundMovePlayerPacket_Pos::new_vec3_bool_bool(
                env, &position, on_ground, collides,
            )?
            .into()
        }
        (None, Some(Rotation { yaw, pitch })) => {
            ServerboundMovePlayerPacket_Rot::new(env, yaw, pitch, on_ground, collides)?.into()
        }
        (Some(position), Some(Rotation { yaw, pitch })) => {
            let position = vec3(env, position)?;
            ServerboundMovePlayerPacket_PosRot::new_vec3_float_float_bool_bool(
                env, &position, yaw, pitch, on_ground, collides,
            )?
            .into()
        }
    })
}

/// Entities turn in steps of this many degrees.
const STEP: f32 = 360.0 / 256.0;

fn read_entity_movement(
    env: &mut Env,
    java: &ClientboundMoveEntityPacket,
) -> Result<packet::ClientboundMoveEntityPacket> {
    let delta = match java.has_pos(env)? {
        true => {
            let delta = java.delta(env)?;
            Some(VecDelta::read(env, delta.into())?)
        }
        false => None,
    };
    let rotation = match java.has_rot(env)? {
        true => {
            let (yaw, pitch) = (java.y_rot(env)?, java.x_rot(env)?);
            Some(Rotation::new(
                f32::from(yaw) * STEP,
                f32::from(pitch) * STEP,
            ))
        }
        false => None,
    };
    Ok(packet::ClientboundMoveEntityPacket {
        entity_id: java.entity_id(env)?,
        delta,
        rotation,
        on_ground: java.on_ground(env)?,
    })
}

fn write_entity_movement<'local>(
    env: &mut Env<'local>,
    packet: &packet::ClientboundMoveEntityPacket,
) -> Result<JObject<'local>> {
    let (id, on_ground) = (packet.entity_id, packet.on_ground);
    let delta = match &packet.delta {
        Some(delta) => {
            let delta = VecDelta::write(env, delta)?;
            env.cast_local::<game::VecDelta>(delta)?
        }
        None => game::VecDelta::zero(env)?,
    };
    // Around the circle, like the game does it.
    let steps = |degrees: f32| ((degrees / STEP).floor() as i32) as i8;
    let rotation = packet.rotation.map(|r| (steps(r.yaw), steps(r.pitch)));
    Ok(match rotation {
        None => ClientboundMoveEntityPacket_Pos::new(env, id, &delta, on_ground)?.into(),
        Some((yaw, pitch)) if packet.delta.is_none() => {
            ClientboundMoveEntityPacket_Rot::new(env, id, yaw, pitch, on_ground)?.into()
        }
        Some((yaw, pitch)) => {
            ClientboundMoveEntityPacket_PosRot::new(env, id, &delta, yaw, pitch, on_ground)?.into()
        }
    })
}
