//! Events of the game.

use events::Event;

use crate::{DVec3, MovementKeys, PlayerState, PlayerView};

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

/// The game starts a tick.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct GameTickEvent {
    /// `None` outside of a world.
    pub player: Option<PlayerView>,
    /// The keys that are down, whatever handlers of [`MovementInputEvent`] make of them.
    pub keys: MovementKeys,
}

/// The local player ticks.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTickEvent {
    /// Whether the player is in water or lava.
    pub in_liquid: bool,
}

/// The keys that move the player this tick; handlers change [`keys`](Self::keys).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementInputEvent {
    pub keys: MovementKeys,
}

/// The local player is moved, by itself or by something else.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct PlayerMoveEvent {
    pub movement: DVec3,
}

/// The server puts the local player somewhere else.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTeleportEvent;

/// The server sets the health of the local player.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct HealthUpdateEvent {
    pub health: f32,
    pub previous_health: f32,
}

/// The player leaves the world, or enters another one.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldChangeEvent;

/// The mouse turns the local player.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct MouseRotationEvent {
    pub delta_x: f64,
    pub delta_y: f64,
    #[event(cancel)]
    pub cancelled: bool,
}

/// How the camera shows the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perspective {
    FirstPerson,
    ThirdPersonBack,
    ThirdPersonFront,
}

/// Decides the perspective for the next tick; handlers change
/// [`perspective`](Self::perspective).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerspectiveEvent {
    pub perspective: Perspective,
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
