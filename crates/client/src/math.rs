use std::ops::Add;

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
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        self.along(other, 1.0)
    }
}

/// Where something looks, in degrees.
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
}
