use crate::{Rotation, Vec3};

/// The movement keys that are down; LiquidBounce's `DirectionalInput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirectionalInput {
    pub forwards: bool,
    pub backwards: bool,
    pub left: bool,
    pub right: bool,
}

impl DirectionalInput {
    /// Whether the keys move the player; opposite keys cancel out.
    pub const fn is_moving(self) -> bool {
        self.forwards != self.backwards || self.left != self.right
    }

    /// The yaw the player moves towards when facing `yaw`; LiquidBounce's
    /// `getMovementDirectionOfInput`.
    pub fn movement_yaw(self, yaw: f32) -> f32 {
        let (turn, side) = match (self.forwards, self.backwards) {
            (false, true) => (180.0, -45.0),
            (true, false) => (0.0, 45.0),
            _ => (0.0, 90.0),
        };
        yaw + turn
            + match (self.left, self.right) {
                (true, false) => -side,
                (false, true) => side,
                _ => 0.0,
            }
    }
}

/// What modules need to know about the local player when an event is emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerState {
    pub input: DirectionalInput,
    pub sneaking: bool,
    /// Slowed down by the item in use (eating, blocking, ...).
    pub slowed_by_item: bool,
}

/// The keys that move the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MovementKeys {
    pub input: DirectionalInput,
    pub jump: bool,
    pub sneak: bool,
}

/// What the local player sees from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerView {
    pub eyes: Vec3,
    pub rotation: Rotation,
}
