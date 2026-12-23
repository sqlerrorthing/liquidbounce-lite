use std::ops::{Add, Sub};

/// A point or direction in the world.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// The point `t` of the way to `other`.
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
            self.z + (other.z - self.z) * t,
        )
    }

    /// The point `distance` away in `direction`.
    pub fn along(self, direction: Self, distance: f64) -> Self {
        Self::new(
            self.x + direction.x * distance,
            self.y + direction.y * distance,
            self.z + direction.z * distance,
        )
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y).hypot(self.z)
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        self.along(other, 1.0)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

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
    pub fn looking_at(point: Vec3, from: Vec3) -> Self {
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
    pub fn direction_vector(self) -> Vec3 {
        let (yaw_sin, yaw_cos) = f64::from(self.yaw).to_radians().sin_cos();
        let (pitch_sin, pitch_cos) = f64::from(self.pitch).to_radians().sin_cos();
        Vec3::new(-yaw_sin * pitch_cos, -pitch_sin, yaw_cos * pitch_cos)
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
