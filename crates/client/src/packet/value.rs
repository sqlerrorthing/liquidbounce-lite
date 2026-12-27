//! What packets are made of.

use crate::{DVec3, Rotation};

/// A side of a block; the game's `Direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

/// Where a click hits a block; the game's `BlockHitResult`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    pub block: [i32; 3],
    pub side: Direction,
    /// The point in the world.
    pub location: DVec3,
    /// Whether the player's head is in the block.
    pub inside: bool,
    /// Whether it is the world border instead of a block.
    pub world_border: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionAndRotation {
    pub position: DVec3,
    pub rotation: Rotation,
}

/// Where the server puts an entity; the game's `PositionMoveRotation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionMoveRotation {
    pub position: DVec3,
    pub movement: DVec3,
    pub rotation: Rotation,
}

/// The parts of a [`PositionMoveRotation`] that are added to what the entity has, instead of
/// replacing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Relative {
    X,
    Y,
    Z,
    Yaw,
    Pitch,
    MovementX,
    MovementY,
    MovementZ,
    /// Turns the movement along with the entity.
    RotateMovement,
}

/// The keys the player holds down; the game's `Input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerInput {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

/// What a [`ServerboundPlayerActionPacket`](super::ServerboundPlayerActionPacket) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerActionKind {
    StartDestroyBlock,
    ChangeDestroyDirection,
    AbortDestroyBlock,
    StopDestroyBlock,
    DropAllItems,
    DropItem,
    ReleaseUseItem,
    SwapItemWithOffhand,
    Stab,
}

/// What a [`ServerboundPlayerCommandPacket`](super::ServerboundPlayerCommandPacket) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerCommandKind {
    StopSleeping,
    StartSprinting,
    StopSprinting,
    StartRidingJump,
    StopRidingJump,
    OpenInventory,
    StartFallFlying,
}

/// What a [`ServerboundClientCommandPacket`](super::ServerboundClientCommandPacket) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientCommandKind {
    PerformRespawn,
    RequestStats,
    RequestGameruleValues,
}
