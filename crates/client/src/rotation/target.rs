use std::fmt;
use std::sync::Arc;

use parking_lot::Mutex;

use super::{MovementCorrection, ProcessContext, RotationProcessor};
use crate::{Rotation, Vec3};

/// What a rotation aims at, for the processors that care how far it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimBox {
    /// The eyes of the player.
    pub eyes: Vec3,
    /// The corner of the entity's box with the lowest coordinates.
    pub min: Vec3,
    /// The opposite corner.
    pub max: Vec3,
}

impl AimBox {
    /// From the eyes to the closest point of the box.
    pub fn distance(&self) -> f64 {
        let outside = |eyes: f64, min: f64, max: f64| (min - eyes).max(eyes - max).max(0.0);
        Vec3::new(
            outside(self.eyes.x, self.min.x, self.max.x),
            outside(self.eyes.y, self.min.y, self.max.y),
            outside(self.eyes.z, self.min.z, self.max.z),
        )
        .length()
    }

    /// Whether `rotation` looks at the box, which is at most `range` away. Walls in
    /// between do not count.
    pub fn is_looked_at(&self, rotation: Rotation, range: f64) -> bool {
        let direction = rotation.direction_vector();
        let (mut near, mut far) = (0.0_f64, range);
        for (eyes, direction, min, max) in [
            (self.eyes.x, direction.x, self.min.x, self.max.x),
            (self.eyes.y, direction.y, self.min.y, self.max.y),
            (self.eyes.z, direction.z, self.min.z, self.max.z),
        ] {
            if direction == 0.0 {
                if eyes < min || eyes > max {
                    return false;
                }
                continue;
            }
            let (a, b) = ((min - eyes) / direction, (max - eyes) / direction);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        near <= far
    }
}

type Reached = Box<dyn FnMut(Rotation) -> bool + Send>;

/// Where to look, and how to get there. Usually made from the module's settings, with
/// [`RotationConfig::target`](super::RotationConfig::target).
pub struct RotationTarget {
    pub rotation: Rotation,
    /// The entity aimed at, if any.
    pub entity: Option<AimBox>,
    /// Turn `rotation` into the next step towards it, one after the other. The first is a
    /// [smoother](super::smooth); without processors the player looks there at once.
    pub processors: Vec<Arc<dyn RotationProcessor>>,
    /// For how many ticks the request lasts if it is not repeated.
    pub ticks_until_reset: u32,
    /// When turning back, how close to the camera (in degrees) the rotation has to be to
    /// leave the player to the camera again.
    pub reset_threshold: f32,
    /// Do not turn while a container (the inventory, a chest, ...) is open.
    pub consider_inventory: bool,
    pub movement_correction: MovementCorrection,
    pub(super) when_reached: Mutex<Option<Reached>>,
}

impl RotationTarget {
    /// Looks at `rotation` at once and for one tick.
    pub fn new(rotation: Rotation) -> Self {
        Self {
            rotation,
            entity: None,
            processors: Vec::new(),
            ticks_until_reset: 1,
            reset_threshold: 1.0,
            consider_inventory: false,
            movement_correction: MovementCorrection::default(),
            when_reached: Mutex::new(None),
        }
    }

    pub fn entity(mut self, entity: AimBox) -> Self {
        self.entity = Some(entity);
        self
    }

    pub fn consider_inventory(mut self, consider: bool) -> Self {
        self.consider_inventory = consider;
        self
    }

    pub fn movement_correction(mut self, correction: MovementCorrection) -> Self {
        self.movement_correction = correction;
        self
    }

    /// Calls `f` with the new rotation after every step towards the target, until it
    /// returns `true`: check there whether the rotation is good enough, and act.
    ///
    /// It runs in the game's tick, before the rotation is sent. A new request of the
    /// module replaces it.
    pub fn when_reached(self, f: impl FnMut(Rotation) -> bool + Send + 'static) -> Self {
        *self.when_reached.lock() = Some(Box::new(f));
        self
    }

    /// The next step from `current` to `goal`: the target's rotation, or the camera's
    /// when turning back.
    pub(super) fn step(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation {
        self.processors
            .iter()
            .fold(goal, |goal, processor| processor.process(cx, current, goal))
    }

    pub(super) fn reached(&self, rotation: Rotation) {
        // Not locked while it runs, as it may do anything.
        let Some(mut f) = self.when_reached.lock().take() else {
            return;
        };
        if !f(rotation) {
            *self.when_reached.lock() = Some(f);
        }
    }
}

impl fmt::Debug for RotationTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RotationTarget")
            .field("rotation", &self.rotation)
            .field("entity", &self.entity)
            .field("processors", &self.processors)
            .field("ticks_until_reset", &self.ticks_until_reset)
            .field("reset_threshold", &self.reset_threshold)
            .field("consider_inventory", &self.consider_inventory)
            .field("movement_correction", &self.movement_correction)
            .finish_non_exhaustive()
    }
}
