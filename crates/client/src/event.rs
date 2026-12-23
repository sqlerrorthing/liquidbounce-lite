//! Events of the game.

use events::Event;

use crate::{DVec3, PlayerState, PlayerView};

/// Which part of the game asks whether the player sprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprintSource {
    /// The sprint key, read while the keyboard input is polled.
    Input,
    /// The checks that start and stop sprinting in the player's movement tick.
    MovementTick,
    /// The sprint state sent to the server.
    Network,
}

/// Decides whether the player sprints; handlers change [`sprint`](Self::sprint).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SprintEvent {
    pub player: PlayerState,
    pub source: SprintSource,
    pub sprint: bool,
}

/// The local player jumps off the ground.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct PlayerJumpEvent {
    pub player: PlayerState,
    /// Upwards speed of the jump.
    pub motion: f32,
    /// Direction of the sprint boost.
    pub yaw: f32,
    #[event(cancel)]
    pub cancelled: bool,
}

/// Asks for rotations, at the start of every tick in a world and before the
/// [`RotationManager`](crate::rotation::RotationManager) turns: what a handler requests
/// with [`RotationCtx::rotate`](crate::rotation::RotationCtx::rotate) counts in this tick.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct RotationUpdateEvent {
    /// The player's own view, whatever the manager made of it.
    pub player: PlayerView,
    /// What the crosshair is on, or the end of the player's reach. `None` if the game has
    /// not looked yet.
    pub crosshair: Option<DVec3>,
}
