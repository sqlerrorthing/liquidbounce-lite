//! What modules draw into the world and over it.
//!
//! Handlers of [`WorldRenderEvent`](crate::event::WorldRenderEvent) and
//! [`OverlayRenderEvent`](crate::event::OverlayRenderEvent) add shapes. How they get on the
//! screen is up to the game's side.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use configuration::Color;
use glam::{DVec3, Mat4, Vec2, Vec3};

use crate::Aabb;

/// LiquidBounce's blue.
pub const LIQUID_BOUNCE: Color = Color::rgb(0x46, 0x77, 0xFF);

/// How long the client has been running. Animations go by it.
pub fn clock() -> Duration {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed()
}

/// The color of now, which goes through the rainbow in ten seconds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn rainbow() -> Color {
    let hue = (clock().as_secs_f32() / 10.0).fract() * 6.0;
    let [r, g, b] = [
        (hue - 3.0).abs() - 1.0,
        2.0 - (hue - 2.0).abs(),
        2.0 - (hue - 4.0).abs(),
    ]
    .map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color::rgb(r, g, b)
}

/// From where a frame shows the world.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Camera {
    pub position: DVec3,
    /// Turns the world, as seen from the position, in front of the camera.
    pub view: Mat4,
    /// With everything that shakes and distorts the world.
    pub projection: Mat4,
}

impl Camera {
    /// Where a point is on a screen of the size `screen`, from the top left. `None` if it
    /// is behind the camera.
    pub fn project(&self, point: DVec3, screen: Vec2) -> Option<Vec2> {
        let point = (point - self.position).as_vec3().extend(1.0);
        let point = self.projection * self.view * point;
        if !point.is_finite() || point.w <= 0.0 {
            return None;
        }
        let from_center = Vec2::new(point.x, -point.y) / point.w;
        Some((from_center + 1.0) * 0.5 * screen)
    }

    /// The direction in the world that is to the right on the screen, of length 1.
    pub fn right(&self) -> Vec3 {
        self.view.row(0).truncate()
    }

    /// The direction in the world that is up on the screen, of length 1.
    pub fn up(&self) -> Vec3 {
        self.view.row(1).truncate()
    }
}

/// A picture to draw in the world.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Picture {
    /// A white spot that fades out.
    Glow,
    /// Four corners.
    Marker1,
    /// Four round corners.
    Marker2,
    /// The path of a PNG or JPEG file.
    File(String),
}

/// Something to draw in the world.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// The faces of a box.
    Box { area: Aabb, color: Color },
    /// The edges of a box, one pixel wide.
    BoxOutline { area: Aabb, color: Color },
    /// Lies flat on the ground. Its color goes from the one inside to the one at the edge.
    Disk {
        center: DVec3,
        radius: f32,
        /// The radius of the hole in it.
        hole: f32,
        inner_color: Color,
        outer_color: Color,
    },
    /// The edge of a disk, two pixels wide.
    Circle {
        center: DVec3,
        radius: f32,
        color: Color,
    },
    /// Stands on the edge of a disk.
    Tube {
        center: DVec3,
        radius: f32,
        height: f32,
        bottom_color: Color,
        top_color: Color,
    },
    Picture {
        picture: Picture,
        center: DVec3,
        /// From the left edge to the right one.
        width: Vec3,
        /// From the lower edge to the upper one.
        height: Vec3,
        /// Multiplies the colors of the picture.
        color: Color,
    },
    /// A heart that stands upright.
    Heart {
        center: DVec3,
        /// Towards its right side, of length 1.
        right: Vec3,
        /// Half as high as the heart.
        size: f32,
        /// How much of it there is, from the left: 1 for all of it.
        fill: f32,
        color: Color,
    },
    /// A ring that lies flat and mirrors the screen.
    Torus {
        center: DVec3,
        radius: f32,
        thickness: f32,
        /// How much of its color comes from the mirrored screen, from 0 to 1.
        reflectivity: f32,
        color: Color,
    },
}

impl Shape {
    /// Lets blocks and entities cover the shape, if it is `covered`.
    pub fn covered(self, covered: bool) -> Drawing {
        Drawing {
            shape: self,
            covered,
        }
    }
}

/// How to draw a shape in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub shape: Shape,
    /// Whether what is in front of the shape covers it. Or else it shows through.
    pub covered: bool,
}

impl From<Shape> for Drawing {
    fn from(shape: Shape) -> Self {
        shape.covered(false)
    }
}

/// Something to draw over the world. Positions are in the pixels of the game's GUI, from the
/// top left of the screen.
#[derive(Debug, Clone, PartialEq)]
pub enum OverlayShape {
    /// A line of text.
    Text {
        text: String,
        center: Vec2,
        /// The size of the font.
        size: f32,
        shadow: bool,
        color: Color,
    },
    Triangle {
        corners: [Vec2; 3],
        color: Color,
        outline_color: Color,
    },
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use glam::camera::rh::proj::directx::perspective;

    use super::*;

    #[test]
    fn finds_points_on_the_screen() {
        let camera = Camera {
            position: DVec3::new(1000.0, 64.0, 1000.0),
            // To the south, as without any turn.
            view: Mat4::from_rotation_y(PI),
            projection: perspective(FRAC_PI_2, 2.0, 0.05, 100.0),
        };
        let screen = Vec2::new(200.0, 100.0);
        let project = |x, y, z| camera.project(camera.position + DVec3::new(x, y, z), screen);
        let is_at = |point: Option<Vec2>, x, y| {
            point.is_some_and(|point| point.abs_diff_eq(Vec2::new(x, y), 0.01))
        };

        assert!(is_at(project(0.0, 0.0, 10.0), 100.0, 50.0));
        // The west is on the right.
        assert!(is_at(project(-10.0, 5.0, 10.0), 150.0, 25.0));
        assert_eq!(project(0.0, 0.0, -10.0), None);
    }
}
