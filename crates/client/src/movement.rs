use crate::item::{Hand, ItemKind};
use crate::{DVec3, Rotation};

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

    /// The keys that move a player who is turned by `degrees` (clockwise, seen from
    /// above) closest to where these keys moved before the turn.
    pub fn turned(self, degrees: f32) -> Self {
        let impulse = |positive: bool, negative: bool| f32::from(positive) - f32::from(negative);
        let forward = impulse(self.forwards, self.backwards);
        let left = impulse(self.left, self.right);
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (forward, left) = (
            (forward * cos + left * sin).round(),
            (left * cos - forward * sin).round(),
        );
        Self {
            forwards: forward > 0.0,
            backwards: forward < 0.0,
            left: left > 0.0,
            right: left < 0.0,
        }
    }

    /// These keys, and those that move the player towards what is `degrees` to the right of
    /// where it looks; LiquidBounce's `getDirectionalInputForDegrees`.
    pub fn towards(mut self, degrees: f32) -> Self {
        /// How far next to a direction is still that direction only.
        const DEAD_ANGLE: f32 = 20.0;

        let angle = degrees.abs();
        self.forwards |= angle < 90.0 - DEAD_ANGLE;
        self.backwards |= angle > 90.0 + DEAD_ANGLE;
        if DEAD_ANGLE < angle && angle < 180.0 - DEAD_ANGLE {
            self.right |= degrees > 0.0;
            self.left |= degrees < 0.0;
        }
        self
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
    pub eyes: DVec3,
    pub rotation: Rotation,
}

/// The item the player is using: eating, drawing, ...
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UsedItem {
    pub kind: ItemKind,
    pub hand: Hand,
    /// Whether it is eaten or drunk.
    pub consumable: bool,
    /// For how many ticks it has been in use.
    pub ticks: u32,
}

/// What the local player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerStatus {
    /// Blocks per tick.
    pub velocity: DVec3,
    /// Whether the keys move the player.
    pub moving: bool,
    pub on_ground: bool,
    /// Whether the player is in water or lava.
    pub in_liquid: bool,
    /// Whether the player has the regeneration effect.
    pub regenerating: bool,
    /// How many ticks the player has existed for.
    pub age: u32,
    pub used_item: Option<UsedItem>,
}
