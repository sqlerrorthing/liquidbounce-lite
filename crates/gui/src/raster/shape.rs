//! Distances to rounded rectangles, and their blurred shadows.

use gpui::{Bounds, Corners, ScaledPixels};

/// How much of a pixel is covered whose center is `distance` outside of an edge.
pub(super) fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// A rectangle with rounded corners.
#[derive(Clone, Copy)]
pub(super) struct Rounded {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) half_width: f32,
    pub(super) half_height: f32,
    /// Top left, top right, bottom right, bottom left.
    pub(super) radii: [f32; 4],
}

impl Rounded {
    pub(super) fn new(bounds: &Bounds<ScaledPixels>, radii: &Corners<ScaledPixels>) -> Self {
        Self {
            left: bounds.origin.x.0,
            top: bounds.origin.y.0,
            half_width: bounds.size.width.0 / 2.0,
            half_height: bounds.size.height.0 / 2.0,
            radii: [
                radii.top_left.0,
                radii.top_right.0,
                radii.bottom_right.0,
                radii.bottom_left.0,
            ],
        }
    }

    /// The vector from the center to a point.
    pub(super) fn offset(&self, x: f32, y: f32) -> (f32, f32) {
        (
            x - self.left - self.half_width,
            y - self.top - self.half_height,
        )
    }

    pub(super) fn max_radius(&self) -> f32 {
        self.radii.into_iter().fold(0.0, f32::max)
    }

    pub(super) fn distance(&self, x: f32, y: f32) -> f32 {
        let (x, y) = self.offset(x, y);
        let radius = self.radii[corner(x, y)];
        corner_distance(
            x.abs() - self.half_width + radius,
            y.abs() - self.half_height + radius,
            radius,
        )
    }
}

/// The index of the corner that is nearest to a point.
pub(super) fn corner(x: f32, y: f32) -> usize {
    match (x < 0.0, y < 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// The distance to the outside edge, for a point relative to the center of the corner's
/// circle.
pub(super) fn corner_distance(x: f32, y: f32, radius: f32) -> f32 {
    if radius == 0.0 {
        x.max(y)
    } else {
        length(x.max(0.0), y.max(0.0)) + x.max(y).min(0.0) - radius
    }
}

/// `hypot` is a call into the C library, and a slow one on Windows.
fn length(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// The distance to an ellipse, positive inside. Close to the edge it is exact enough.
pub(super) fn ellipse_distance(x: f32, y: f32, width: f32, height: f32) -> f32 {
    let (across, down) = (x / width, y / height);
    let length = length(across, down);
    if !length.is_finite() || length == 0.0 {
        return -1.0;
    }
    (1.0 - length) * (width + height) * 0.5
}

/// Raph Levien's approximation of a blurred rounded rectangle.
/// <https://raphlinus.github.io/graphics/2020/04/21/blurred-rounded-rects.html>
pub(super) struct Blurred {
    shape: Rounded,
    half_width: f32,
    half_height: f32,
    inverse: f32,
    min_edge: f32,
    /// Radius, exponent and scale of each corner.
    corners: [(f32, f32, f32); 4],
}

impl Blurred {
    pub(super) fn new(shape: Rounded, sigma: f32) -> Self {
        let (width, height) = (shape.half_width * 2.0, shape.half_height * 2.0);
        let s = (sigma * std::f32::consts::SQRT_2).max(1e-6);
        let inverse = s.recip();
        let min_edge = width.min(height);
        let max_radius = 0.5 * min_edge;
        let (across, down) = (0.5 * inverse * width, 0.5 * inverse * height);
        let delta = 1.25 * s * ((-across * across).exp() - (-down * down).exp());
        let (width, height) = (width + delta.min(0.0), height - delta.max(0.0));
        Self {
            shape,
            half_width: 0.5 * width,
            half_height: 0.5 * height,
            inverse,
            min_edge,
            corners: shape.radii.map(|radius| {
                let inner = radius.hypot(1.15 * s).min(max_radius);
                let outer = radius.hypot(2.0 * s).min(max_radius);
                let peak = inverse * 0.5 * (width.max(height) - 0.5 * radius);
                (outer, 2.0 * outer / inner, 0.5 * erf(peak))
            }),
        }
    }

    pub(super) fn coverage(&self, x: f32, y: f32) -> f32 {
        let (x, y) = self.shape.offset(x, y);
        let (radius, exponent, scale) = self.corners[corner(x, y)];
        let x = x.abs() - (self.half_width - radius);
        let y = y.abs() - (self.half_height - radius);
        let outside = if x > 0.0 && y > 0.0 {
            (x.powf(exponent) + y.powf(exponent)).powf(exponent.recip())
        } else {
            x.max(0.0) + y.max(0.0)
        };
        let distance = outside + x.max(y).min(0.0) - radius;
        scale * (erf(self.inverse * (self.min_edge + distance)) - erf(self.inverse * distance))
    }
}

fn erf(x: f32) -> f32 {
    let x = x.clamp(-10.0, 10.0) * std::f32::consts::FRAC_2_SQRT_PI;
    let xx = x * x;
    let y = x + (0.24295 + (0.03395 + 0.0104 * xx) * xx) * (x * xx);
    y / (1.0 + y * y).sqrt()
}

#[cfg(test)]
mod tests {
    use super::{Blurred, Rounded, coverage};

    const SHAPE: Rounded = Rounded {
        left: 10.0,
        top: 10.0,
        half_width: 50.0,
        half_height: 20.0,
        radii: [8.0, 0.0, 8.0, 8.0],
    };

    #[test]
    fn corners_are_cut_off_where_they_are_rounded() {
        assert!(coverage(SHAPE.distance(10.5, 10.5)) < 0.01);
        assert!(coverage(SHAPE.distance(109.5, 10.5)) > 0.99);
        assert!(coverage(SHAPE.distance(60.0, 30.0)) > 0.99);
        assert!(coverage(SHAPE.distance(60.0, 51.0)) < 0.01);
    }

    #[test]
    fn a_shadow_fades_out() {
        let shadow = Blurred::new(SHAPE, 4.0);
        let inside = shadow.coverage(60.0, 30.0);
        let edge = shadow.coverage(60.0, 50.0);
        let outside = shadow.coverage(60.0, 70.0);
        assert!(inside > 0.95, "{inside}");
        assert!((0.4..0.6).contains(&edge), "{edge}");
        assert!(outside < 0.01, "{outside}");
    }
}
