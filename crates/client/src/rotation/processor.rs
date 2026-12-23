//! Steps between the target of a request and the rotation the player gets.

use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;

use configuration::{Config, handlers};
use parking_lot::Mutex;

use super::AimBox;
use crate::Rotation;
use crate::event::RotationUpdateEvent;

/// What processors know besides the rotations.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ProcessContext {
    /// The rotation a tick before the current one, the camera's if the manager was idle.
    pub last: Rotation,
    /// The same, `None` if the manager was idle.
    pub last_managed: Option<Rotation>,
    /// The rotation the server knows.
    pub server: Rotation,
    /// The target of the previous step.
    pub previous_target: Option<Rotation>,
    /// The entity aimed at; `None` when turning back.
    pub entity: Option<AimBox>,
}

/// Changes how the player turns; LiquidBounce's `RotationProcessor`.
pub trait RotationProcessor: fmt::Debug + Send + Sync {
    /// The rotation to have next, `current` being the one of now. `goal` is where to turn
    /// to, or what the processor before this one made of it.
    fn process(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation;
}

/// A random number of `range`.
pub(super) fn random(range: &RangeInclusive<f32>) -> f32 {
    range.start() + (range.end() - range.start()) * fastrand::f32()
}

/// Whether something with a chance of `percent` happens.
fn chance(percent: u32) -> bool {
    fastrand::u32(0..100) < percent
}

/// Halts aiming for a moment every now and then.
#[derive(Config, Debug, Clone)]
pub struct ShortStop {
    #[config(range = 1..=25, default = 3, suffix = "%")]
    pub rate: u32,
    #[config(range = 1..=5, default = 1..=2, suffix = "ticks")]
    pub duration: RangeInclusive<u32>,
    /// Ticks left to stop for. Shared with the clones, which are what processes.
    #[config(skip)]
    left: Arc<Mutex<u32>>,
}

impl RotationProcessor for ShortStop {
    fn process(&self, _: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation {
        let mut left = self.left.lock();
        if chance(self.rate) {
            *left = fastrand::u32(self.duration.clone());
        }
        if *left == 0 {
            return goal;
        }
        *left -= 1;
        current.towards(goal, random(&(0.0..=0.1)), random(&(0.0..=0.1)))
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Miss {
    ticks_left: u32,
    shift: Rotation,
}

/// Misses the target on purpose every now and then.
#[derive(Config, Debug, Clone)]
pub struct Fail {
    #[config(range = 1..=100, default = 3, suffix = "%")]
    pub rate: u32,
    #[config(range = 0.01..=0.99, default = 0.04)]
    pub factor: f32,
    #[config(range = 1.0..=90.0, default = 5.0..=10.0, suffix = "°")]
    pub strength_horizontal: RangeInclusive<f32>,
    #[config(range = 0.0..=90.0, default = 0.0..=2.0, suffix = "°")]
    pub strength_vertical: RangeInclusive<f32>,
    /// How long a miss lasts.
    #[config(range = 0..=20, default = 1..=4, suffix = "ticks")]
    pub transition_in_duration: RangeInclusive<u32>,
    /// Shared with the clones, which are what processes.
    #[config(skip)]
    miss: Arc<Mutex<Miss>>,
}

impl Fail {
    /// Whether the target is being missed right now.
    pub fn is_failing(&self) -> bool {
        self.miss.lock().ticks_left > 0
    }
}

#[handlers]
impl Fail {
    #[on(RotationUpdateEvent, priority = HIGHEST)]
    fn roll(&mut self) {
        let mut miss = self.miss.lock();
        if !chance(self.rate) {
            miss.ticks_left = miss.ticks_left.saturating_sub(1);
            return;
        }
        let shift = |strength: &RangeInclusive<f32>| {
            let shift = random(strength);
            if fastrand::bool() { shift } else { -shift }
        };
        *miss = Miss {
            ticks_left: fastrand::u32(self.transition_in_duration.clone()),
            shift: Rotation::new(
                shift(&self.strength_horizontal),
                shift(&self.strength_vertical),
            ),
        };
    }
}

impl RotationProcessor for Fail {
    fn process(&self, cx: &ProcessContext, _: Rotation, goal: Rotation) -> Rotation {
        let miss = *self.miss.lock();
        let Some(last) = cx.last_managed.filter(|_| miss.ticks_left > 0) else {
            return goal;
        };
        Rotation {
            yaw: goal.yaw + (last.yaw - cx.server.yaw) * self.factor + miss.shift.yaw,
            pitch: goal.pitch + (last.pitch - cx.server.pitch) * self.factor + miss.shift.pitch,
        }
    }
}
