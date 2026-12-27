//! Packets of which the game has several classes, for each combination of what they have.

use super::data::VecDelta;
use crate::{DVec3, Rotation};

/// Moves the player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerboundMovePlayerPacket {
    pub position: Option<DVec3>,
    pub rotation: Option<Rotation>,
    pub on_ground: bool,
    pub horizontal_collision: bool,
}

/// Moves an entity a bit.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientboundMoveEntityPacket {
    pub entity_id: i32,
    /// In 1/4096 of a block.
    pub delta: Option<VecDelta>,
    pub rotation: Option<Rotation>,
    pub on_ground: bool,
}
