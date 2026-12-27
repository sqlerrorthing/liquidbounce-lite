//! What the game sends to the server.

use super::{
    BlockHit, ClientCommandKind, Direction, PlayerActionKind, PlayerCommandKind, PlayerInput,
    PositionAndRotation, RawPacket,
};
use crate::item::Hand;
use crate::{DVec3, Rotation};

/// Answers a [`ClientboundPlayerPositionPacket`](super::ClientboundPlayerPositionPacket).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundAcceptTeleportationPacket {
    pub id: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundAttackPacket {
    pub entity: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerboundChatCommandPacket {
    /// Without the slash.
    pub command: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerboundChatPacket {
    /// The signature, if there is one, is only valid for the original one.
    pub message: String,
    /// What else is in it. Take it from a packet the game has made.
    pub rest: RawPacket,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundClientCommandPacket {
    pub action: ClientCommandKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundClientTickEndPacket;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerboundCommandSuggestionPacket {
    pub id: i32,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundContainerButtonClickPacket {
    pub container_id: i32,
    pub button_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundContainerClosePacket {
    pub container_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundContainerSlotStateChangedPacket {
    pub slot_id: i32,
    pub container_id: i32,
    pub enabled: bool,
}

/// Uses an item on an entity, or the entity itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundInteractPacket {
    pub entity: i32,
    pub hand: Hand,
    /// Relative to the entity.
    pub location: DVec3,
    pub sneaking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundKeepAlivePacket {
    pub id: i64,
}

/// Moves the player. The game has a class for each combination of a position and a rotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundMovePlayerPacket {
    pub position: Option<DVec3>,
    pub rotation: Option<Rotation>,
    pub on_ground: bool,
    pub horizontal_collision: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundMoveVehiclePacket {
    pub moving_to: PositionAndRotation,
    pub on_ground: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPaddleBoatPacket {
    pub left: bool,
    pub right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPickItemFromBlockPacket {
    pub block: [i32; 3],
    pub include_data: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPickItemFromEntityPacket {
    pub entity: i32,
    pub include_data: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPlayerAbilitiesPacket {
    pub flying: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPlayerActionPacket {
    pub action: PlayerActionKind,
    pub block: [i32; 3],
    pub side: Direction,
    /// The game counts these, and the server confirms them.
    pub sequence: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPlayerCommandPacket {
    /// The player. An entity of this id has to exist.
    pub entity: i32,
    pub action: PlayerCommandKind,
    pub data: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPlayerInputPacket {
    pub input: PlayerInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPlayerLoadedPacket;

/// Answers a [`ClientboundPingPacket`](super::ClientboundPingPacket).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPongPacket {
    pub id: i32,
}

/// Swings the hand for an attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundPunchPacket;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerboundRenameItemPacket {
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundSelectBundleItemPacket {
    pub slot_id: i32,
    pub selected_item: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundSelectTradePacket {
    pub item: i32,
}

/// Selects a hotbar slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerboundSetCarriedItemPacket {
    pub slot: i32,
}

/// Uses an item on a block, or the block itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundUseItemOnPacket {
    pub hand: Hand,
    pub hit: BlockHit,
    /// The game counts these, and the server confirms them.
    pub sequence: i32,
}

/// Uses an item, without a block or an entity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundUseItemPacket {
    pub hand: Hand,
    /// The game counts these, and the server confirms them.
    pub sequence: i32,
    pub yaw: f32,
    pub pitch: f32,
}
