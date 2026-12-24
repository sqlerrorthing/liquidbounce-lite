mod curve;

use std::ops::{Add, RangeInclusive};

use glam::DVec3;

pub(crate) use curve::curve_at;

/// Brings an angle into `-180.0..180.0`; Minecraft's `Mth.wrapDegrees`.
pub(crate) fn wrap_degrees(angle: f32) -> f32 {
    let wrapped = angle % 360.0;
    if wrapped >= 180.0 {
        wrapped - 360.0
    } else if wrapped < -180.0 {
        wrapped + 360.0
    } else {
        wrapped
    }
}

/// `Entity.turn` multiplies the cursor's movement by this.
pub(crate) const DEGREES_PER_DELTA: f32 = 0.15;

/// How far `Entity.turn` turns.
pub(crate) fn mouse_turn(cursor_x: f64, cursor_y: f64) -> Rotation {
    let [yaw, pitch] = [cursor_x, cursor_y].map(|delta| delta as f32 * DEGREES_PER_DELTA);
    Rotation::new(yaw, pitch)
}

/// A random number of `range`.
pub(crate) fn random(range: &RangeInclusive<f32>) -> f32 {
    range.start() + (range.end() - range.start()) * fastrand::f32()
}

/// Whether something with a chance of `percent` happens.
pub(crate) fn chance(percent: u32) -> bool {
    fastrand::u32(0..100) < percent
}

/// A random number of the standard normal distribution.
pub(crate) fn gaussian() -> f64 {
    // Not 0, which has no logarithm.
    let radius = (-2.0 * (1.0 - fastrand::f64()).ln()).sqrt();
    radius * (std::f64::consts::TAU * fastrand::f64()).cos()
}

/// Where something looks, in degrees. Yaw 0 looks towards +z and grows clockwise; pitch
/// -90 looks up.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rotation {
    pub yaw: f32,
    pub pitch: f32,
}

impl Rotation {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(yaw: f32, pitch: f32) -> Self {
        Self { yaw, pitch }
    }

    /// The rotation that looks at `point` from `from` (the eyes).
    pub fn looking_at(point: DVec3, from: DVec3) -> Self {
        let to = point - from;
        Self {
            yaw: wrap_degrees(to.z.atan2(to.x).to_degrees() as f32 - 90.0),
            pitch: -to.y.atan2(to.x.hypot(to.z)).to_degrees() as f32,
        }
    }

    /// Turned by the mouse; the pitch stops at straight up and down.
    pub fn turned(self, yaw: f32, pitch: f32) -> Self {
        Self::new(self.yaw + yaw, (self.pitch + pitch).clamp(-90.0, 90.0))
    }

    /// The direction it looks in, of length 1.
    pub fn direction_vector(self) -> DVec3 {
        let (yaw_sin, yaw_cos) = f64::from(self.yaw).to_radians().sin_cos();
        let (pitch_sin, pitch_cos) = f64::from(self.pitch).to_radians().sin_cos();
        DVec3::new(-yaw_sin * pitch_cos, -pitch_sin, yaw_cos * pitch_cos)
    }

    /// What to add to get to `other`. Yaw takes the shorter way round; pitch does not
    /// wrap.
    pub fn delta_to(self, other: Self) -> Self {
        Self {
            yaw: wrap_degrees(other.yaw - self.yaw),
            pitch: other.pitch - self.pitch,
        }
    }

    /// How far the mouse has to move to get to `other`, in degrees. Unlike the angle
    /// between the directions, yaw counts in full when looking straight up or down.
    pub fn distance_to(self, other: Self) -> f32 {
        self.delta_to(other).length()
    }

    /// The length of a delta.
    pub fn length(self) -> f32 {
        self.yaw.hypot(self.pitch)
    }

    /// Goes straight towards `other`, by at most `yaw` and `pitch` degrees when only that
    /// axis has to turn.
    pub fn towards(self, other: Self, yaw: f32, pitch: f32) -> Self {
        let delta = self.delta_to(other);
        let distance = delta.length();
        if distance == 0.0 {
            return self;
        }
        let max_yaw = (delta.yaw / distance).abs() * yaw;
        let max_pitch = (delta.pitch / distance).abs() * pitch;
        self + Self {
            yaw: delta.yaw.clamp(-max_yaw, max_yaw),
            pitch: delta.pitch.clamp(-max_pitch, max_pitch),
        }
    }

    /// The rotation at `t` between this one (0) and `other` (1), without wrapping.
    pub fn interpolate_to(self, other: Self, t: f32) -> Self {
        Self {
            yaw: self.yaw + (other.yaw - self.yaw) * t,
            pitch: self.pitch + (other.pitch - self.pitch) * t,
        }
    }

    /// The closest rotation that a mouse can reach from `from`, when it turns the player
    /// in steps of `step` degrees. The yaw continues the one of `from` instead of
    /// jumping by a full turn. LiquidBounce's `normalize` ("GCD fix").
    pub fn in_mouse_steps(self, from: Self, step: f64) -> Self {
        let delta = from.delta_to(self);
        let round = |angle: f32| ((f64::from(angle) / step).round() * step) as f32;
        Self {
            yaw: from.yaw + round(delta.yaw),
            pitch: (from.pitch + round(delta.pitch)).clamp(-90.0, 90.0),
        }
    }
}

impl Add for Rotation {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.yaw + other.yaw, self.pitch + other.pitch)
    }
}
