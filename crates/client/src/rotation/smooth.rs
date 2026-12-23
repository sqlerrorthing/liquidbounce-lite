//! Turning smoothly; LiquidBounce's `anglesmooth`.
//!
//! LiquidBounce's `AI` mode is missing: it needs its neural network and the engine for it.

use std::fmt;
use std::ops::RangeInclusive;

use configuration::{Config, Toggleable};

use super::processor::random;
use super::{ProcessContext, RotationProcessor};
use crate::Rotation;
use crate::math::wrap_degrees;

/// The first processor of a target: decides how far to turn per tick.
pub trait Smoother: RotationProcessor {
    /// How many ticks it takes from `current` until the last step to `goal`, at the
    /// slowest speed: 0 if the next step gets there.
    fn ticks(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> u32;
}

/// How to turn, for modules that aim at anything.
#[derive(Config, Debug, Clone)]
pub enum AngleSmooth {
    Linear(Linear),
    Sigmoid(Sigmoid),
    Acceleration(Acceleration),
}

/// How to turn, for modules that aim at entities.
#[derive(Config, Debug, Clone)]
pub enum CombatAngleSmooth {
    Linear(Linear),
    Sigmoid(Sigmoid),
    Interpolation(Interpolation),
    Acceleration(Acceleration),
}

impl AngleSmooth {
    fn mode(&self) -> &dyn Smoother {
        match self {
            Self::Linear(mode) => mode,
            Self::Sigmoid(mode) => mode,
            Self::Acceleration(mode) => mode,
        }
    }
}

impl CombatAngleSmooth {
    fn mode(&self) -> &dyn Smoother {
        match self {
            Self::Linear(mode) => mode,
            Self::Sigmoid(mode) => mode,
            Self::Interpolation(mode) => mode,
            Self::Acceleration(mode) => mode,
        }
    }
}

macro_rules! delegate {
    ($($modes:ty),*) => {$(
        impl RotationProcessor for $modes {
            fn process(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation {
                self.mode().process(cx, current, goal)
            }
        }

        impl Smoother for $modes {
            fn ticks(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> u32 {
                self.mode().ticks(cx, current, goal)
            }
        }
    )*};
}

delegate!(AngleSmooth, CombatAngleSmooth);

/// How the speed of this tick is picked from a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Random,
    Slowest,
}

impl Pick {
    fn from(self, range: &RangeInclusive<f32>) -> f32 {
        match self {
            Self::Random => random(range),
            Self::Slowest => *range.start(),
        }
    }
}

/// A smoother that goes [straight](Rotation::towards) to the goal, with a speed that only
/// depends on what is left; LiquidBounce's `FactorAngleSmooth`.
trait Straight: fmt::Debug + Send + Sync {
    /// The most degrees of yaw and pitch to turn by.
    fn speed(&self, cx: &ProcessContext, current: Rotation, goal: Rotation, pick: Pick)
    -> [f32; 2];
}

impl<S: Straight> RotationProcessor for S {
    fn process(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation {
        let [yaw, pitch] = self.speed(cx, current, goal, Pick::Random);
        current.towards(goal, yaw, pitch)
    }
}

impl<S: Straight> Smoother for S {
    fn ticks(&self, cx: &ProcessContext, mut current: Rotation, goal: Rotation) -> u32 {
        const CLOSE: f32 = 2.0;
        const MAX_TICKS: u32 = 80;
        for ticks in 0..MAX_TICKS {
            let [yaw, pitch] = self.speed(cx, current, goal, Pick::Slowest);
            current = current.towards(goal, yaw, pitch);
            if current.distance_to(goal) <= CLOSE {
                return ticks;
            }
        }
        MAX_TICKS
    }
}

/// The same speed all the way.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct Linear {
    #[config(range = 0.0..=180.0, default = 180.0..=180.0)]
    pub horizontal_turn_speed: RangeInclusive<f32>,
    #[config(range = 0.0..=180.0, default = 180.0..=180.0)]
    pub vertical_turn_speed: RangeInclusive<f32>,
}

impl Straight for Linear {
    fn speed(&self, _: &ProcessContext, _: Rotation, _: Rotation, pick: Pick) -> [f32; 2] {
        [
            pick.from(&self.horizontal_turn_speed),
            pick.from(&self.vertical_turn_speed),
        ]
    }
}

/// `1 / (1 + e^x)` falling to 0 as the goal gets closer than `midpoint` (1 is 120 degrees).
fn sigmoid(distance: f32, steepness: f32, midpoint: f32) -> f32 {
    1.0 / (1.0 + (-steepness * (distance / 120.0 - midpoint)).exp())
}

/// Slows down close to the goal.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct Sigmoid {
    #[config(range = 0.0..=180.0, default = 180.0..=180.0)]
    pub horizontal_turn_speed: RangeInclusive<f32>,
    #[config(range = 0.0..=180.0, default = 180.0..=180.0)]
    pub vertical_turn_speed: RangeInclusive<f32>,
    #[config(range = 0.0..=20.0, default = 10.0)]
    pub steepness: f32,
    #[config(range = 0.0..=1.0, default = 0.3)]
    pub midpoint: f32,
}

impl Straight for Sigmoid {
    fn speed(&self, _: &ProcessContext, current: Rotation, goal: Rotation, pick: Pick) -> [f32; 2] {
        let distance = current.distance_to(goal).min(180.0);
        let factor = sigmoid(distance, self.steepness, self.midpoint);
        [&self.horizontal_turn_speed, &self.vertical_turn_speed]
            .map(|speed| (factor * pick.from(speed)).clamp(0.0, 180.0))
    }
}

/// Turns by a part of what is left: starts slowly, along a Bézier curve, and slows down
/// close to the goal, along a sigmoid.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct Interpolation {
    #[config(range = 1.0..=100.0, step = 1.0, default = 80.0..=85.0, suffix = "%")]
    pub horizontal_speed: RangeInclusive<f32>,
    #[config(range = 1.0..=100.0, step = 1.0, default = 20.0..=25.0, suffix = "%")]
    pub vertical_speed: RangeInclusive<f32>,
    /// How much faster to turn when the target jumps.
    #[config(range = 0.0..=100.0, step = 1.0, default = 95.0..=100.0, suffix = "%")]
    pub direction_change_factor: RangeInclusive<f32>,
    /// Where the Bézier curve ends and the sigmoid begins; 1 is 180 degrees.
    #[config(range = 0.0..=1.0, default = 0.35)]
    pub midpoint: f32,
}

impl Interpolation {
    /// The part of `angle` to turn by.
    fn factor(&self, angle: f32, speed: f32, direction_change: f32) -> f32 {
        let t = (angle / 180.0).clamp(0.0, 1.0);
        if t > self.midpoint {
            let left = 1.0 - t;
            let bezier = t * t * 0.05 + 2.0 * t * left + left * left;
            bezier * speed
        } else {
            let sigmoid = 1.0 / (1.0 + (-0.5 * (t - 0.3)).exp());
            sigmoid * (speed + direction_change).clamp(0.0, 1.0)
        }
    }
}

impl Straight for Interpolation {
    fn speed(
        &self,
        cx: &ProcessContext,
        current: Rotation,
        goal: Rotation,
        pick: Pick,
    ) -> [f32; 2] {
        let left = current.delta_to(goal);
        let direction_change = match cx.previous_target {
            Some(previous) if pick == Pick::Random => {
                (previous.distance_to(goal) / 180.0).clamp(0.0, 1.0)
                    * random(&self.direction_change_factor)
                    / 100.0
            }
            _ => 0.0,
        };
        [
            (left.yaw, &self.horizontal_speed),
            (left.pitch, &self.vertical_speed),
        ]
        .map(|(angle, speed)| {
            let speed = pick.from(speed) / 100.0;
            self.factor(angle.abs(), speed, direction_change) * angle.abs()
        })
    }
}

/// Another acceleration while looking at the target.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct DynamicAccel {
    /// Changes the acceleration with every block to the target.
    #[config(range = -2.0..=2.0, default = -1.393)]
    pub coef_distance: f32,
    #[config(range = 1.0..=180.0, default = 17.0..=20.0)]
    pub yaw_crosshair_accel: RangeInclusive<f32>,
    #[config(range = 1.0..=180.0, default = 17.0..=20.0)]
    pub pitch_crosshair_accel: RangeInclusive<f32>,
}

/// A random error in proportion to the acceleration.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct AccelerationError {
    #[config(range = 0.01..=1.0, default = 0.1)]
    pub yaw_accel_error: f32,
    #[config(range = 0.01..=1.0, default = 0.1)]
    pub pitch_accel_error: f32,
}

/// A random error in degrees.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct ConstantError {
    #[config(range = 0.01..=1.0, default = 0.1)]
    pub yaw_constant_error: f32,
    #[config(range = 0.01..=1.0, default = 0.1)]
    pub pitch_constant_error: f32,
}

/// Accelerates less close to the goal.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct SigmoidDeceleration {
    #[config(range = 0.0..=20.0, default = 10.0)]
    pub steepness: f32,
    #[config(range = 0.0..=1.0, default = 0.3)]
    pub midpoint: f32,
}

/// Turns like something with a mass: the speed changes by a limited amount per tick.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct Acceleration {
    #[config(range = 1.0..=180.0, default = 20.0..=25.0)]
    pub yaw_acceleration: RangeInclusive<f32>,
    #[config(range = 1.0..=180.0, default = 20.0..=25.0)]
    pub pitch_acceleration: RangeInclusive<f32>,
    pub dynamic_accel: Toggleable<DynamicAccel>,
    #[config(default = Toggleable::enabled(AccelerationError::default()))]
    pub acceleration_error: Toggleable<AccelerationError>,
    #[config(default = Toggleable::enabled(ConstantError::default()))]
    pub constant_error: Toggleable<ConstantError>,
    pub sigmoid_deceleration: Toggleable<SigmoidDeceleration>,
}

impl Acceleration {
    /// What to turn by, after `previous` in the last tick and with `left` to go.
    fn turn(&self, previous: Rotation, left: Rotation, entity: Option<(f64, bool)>) -> Rotation {
        let (distance, looked_at) = entity.unwrap_or_default();
        let slowdown = match &self.sigmoid_deceleration {
            Toggleable {
                enabled: true,
                inner,
            } => sigmoid(left.length(), inner.steepness, inner.midpoint),
            _ => 1.0,
        };
        let offset = self.dynamic_accel.coef_distance * distance as f32;
        let [yaw, pitch] = if self.dynamic_accel.enabled && looked_at {
            [
                &self.dynamic_accel.yaw_crosshair_accel,
                &self.dynamic_accel.pitch_crosshair_accel,
            ]
        } else {
            [&self.yaw_acceleration, &self.pitch_acceleration]
        };
        let error = |on: bool, error: f32| if on { random(&(-error..=error)) } else { 0.0 };
        let proportional = &self.acceleration_error;
        let constant = &self.constant_error;
        let turn = |left: f32, previous: f32, limit: &RangeInclusive<f32>, errors: [f32; 2]| {
            let (min, max) = (offset - random(limit), offset + random(limit));
            let acceleration = wrap_degrees(left - previous).clamp(min, max) * slowdown;
            let errors = [
                error(proportional.enabled, errors[0]) * acceleration,
                error(constant.enabled, errors[1]),
            ];
            previous + acceleration + errors[0] + errors[1]
        };
        Rotation {
            yaw: turn(
                left.yaw,
                previous.yaw,
                yaw,
                [proportional.yaw_accel_error, constant.yaw_constant_error],
            ),
            pitch: turn(
                left.pitch,
                previous.pitch,
                pitch,
                [
                    proportional.pitch_accel_error,
                    constant.pitch_constant_error,
                ],
            ),
        }
    }
}

impl RotationProcessor for Acceleration {
    fn process(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> Rotation {
        let entity = cx.entity.map(|entity| {
            let distance = entity.distance();
            (distance, entity.is_looked_at(current, distance.max(3.0)))
        });
        let previous = cx.last.delta_to(current);
        current + self.turn(previous, current.delta_to(goal), entity)
    }
}

impl Smoother for Acceleration {
    fn ticks(&self, cx: &ProcessContext, current: Rotation, goal: Rotation) -> u32 {
        let left = current.delta_to(goal);
        let turn = self.turn(cx.last.delta_to(current), left, None);
        let ticks = |left: f32, turn: f32| {
            let ticks = (left / turn).abs().floor();
            if ticks.is_finite() { ticks as u32 } else { 0 }
        };
        ticks(left.yaw, turn.yaw).max(ticks(left.pitch, turn.pitch))
    }
}
