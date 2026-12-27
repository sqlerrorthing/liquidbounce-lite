//! What the server sends to the game.

use super::{PositionAndRotation, PositionMoveRotation, RawPacket, Relative};
use crate::DVec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundAnimatePacket {
    /// To change the packet, an entity of this id has to exist.
    pub entity: i32,
    pub action: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundBlockChangedAckPacket {
    pub sequence: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundBlockDestructionPacket {
    /// The id of the entity that breaks it.
    pub id: i32,
    pub block: [i32; 3],
    pub progress: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundContainerClosePacket {
    pub container_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundContainerSetDataPacket {
    pub container_id: i32,
    pub id: i32,
    pub value: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundDamageEventPacket {
    pub entity: i32,
    /// The id of the entity that is to blame, plus 1. 0 if there is none.
    pub source_cause: i32,
    /// The id of the entity that hits, like an arrow, plus 1. 0 if there is none.
    pub source_direct: i32,
    pub source_position: Option<DVec3>,
    /// What else is in it. Take it from a packet the game has made.
    pub rest: RawPacket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundEntityEventPacket {
    /// To change the packet, an entity of this id has to exist.
    pub entity: i32,
    pub event: i8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundExplodePacket {
    pub center: DVec3,
    pub radius: f32,
    pub block_count: i32,
    pub player_knockback: Option<DVec3>,
    pub play_sound: bool,
    /// What else is in it. Take it from a packet the game has made.
    pub rest: RawPacket,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundHurtAnimationPacket {
    pub entity: i32,
    pub yaw: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundKeepAlivePacket {
    pub id: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundLevelEventPacket {
    pub event: i32,
    pub block: [i32; 3],
    pub data: i32,
    pub global: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundMoveVehiclePacket {
    pub moving_to: PositionAndRotation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundPingPacket {
    pub id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundPlayerAbilitiesPacket {
    pub invulnerable: bool,
    pub flying: bool,
    pub can_fly: bool,
    pub instant_build: bool,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

/// Teleports the player.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundPlayerPositionPacket {
    pub id: i32,
    pub change: PositionMoveRotation,
    /// In the order of [`Relative`].
    pub relatives: Vec<Relative>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundPlayerRotationPacket {
    pub yaw: f32,
    pub relative_yaw: bool,
    pub pitch: f32,
    pub relative_pitch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientboundRemoveEntitiesPacket {
    pub entities: Vec<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundSetEntityMotionPacket {
    pub entity: i32,
    pub movement: DVec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundSetExperiencePacket {
    pub progress: f32,
    pub total: i32,
    pub level: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundSetHealthPacket {
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundSetHeldSlotPacket {
    pub slot: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundSetTimePacket {
    pub game_time: i64,
    /// What else is in it. Take it from a packet the game has made.
    pub rest: RawPacket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientboundTakeItemEntityPacket {
    pub item: i32,
    pub collector: i32,
    pub amount: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundTeleportEntityPacket {
    pub entity: i32,
    pub change: PositionMoveRotation,
    /// In the order of [`Relative`].
    pub relatives: Vec<Relative>,
    pub on_ground: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClientboundTickingStatePacket {
    pub tick_rate: f32,
    pub frozen: bool,
}
