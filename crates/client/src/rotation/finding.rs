//! Finds a rotation to look at a box with.

use crate::aabb::{Aabb, surface_points};
use crate::{DVec3, Rotation};

/// How far something may be, with and without a wall in between.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reachable {
    pub range: f64,
    pub walls_range: f64,
}

impl Reachable {
    /// The square of the range that counts.
    fn squared(self, visible: bool) -> f64 {
        let range = if visible {
            self.range
        } else {
            self.walls_range
        };
        range * range
    }
}

/// The rotation from `eyes` to `preferred`, if that point of the box is within reach, or
/// else to the point that needs the smallest turn from there. Points that are visible come
/// first; `is_visible` tells whether nothing is between two points.
///
/// LiquidBounce's `raytraceBox`.
pub fn look_at_box(
    eyes: DVec3,
    aabb: &Aabb,
    reach: Reachable,
    preferred: DVec3,
    is_visible: impl Fn(DVec3, DVec3) -> bool,
) -> Option<Rotation> {
    // Whether the first point that is hit on the way to `spot` is within reach, and visible.
    let check = |to: DVec3| {
        let spot = aabb.first_hit(eyes, to)?;
        let visible = is_visible(eyes, spot);
        let reached = eyes.distance_squared(spot) < reach.squared(visible);
        reached.then_some((spot, visible))
    };
    if let Some((spot, _)) = check(preferred) {
        return Some(Rotation::looking_at(spot, eyes));
    }

    let base = Rotation::looking_at(preferred, eyes);
    let spots = [preferred, aabb.nearest_point(eyes)]
        .into_iter()
        .chain(surface_points(eyes, aabb));
    spots
        // Farther than the spot, which may be on the surface.
        .filter_map(|spot| Some((spot, check(eyes + (spot - eyes) * 2.0)?.1)))
        .map(|(spot, visible)| {
            let rotation = Rotation::looking_at(spot, eyes);
            (rotation, visible, base.distance_to(rotation))
        })
        .min_by(|(_, a_visible, a), (_, b_visible, b)| {
            b_visible.cmp(a_visible).then(a.total_cmp(b))
        })
        .map(|(rotation, ..)| rotation)
}

/// Whether any point of the box is within reach of `eyes`; LiquidBounce's `canSeeBox`.
pub fn can_see_box(
    eyes: DVec3,
    aabb: &Aabb,
    reach: Reachable,
    is_visible: impl Fn(DVec3, DVec3) -> bool,
) -> bool {
    aabb.contains(eyes)
        || surface_points(eyes, aabb).into_iter().any(|point| {
            let distance = eyes.distance_squared(point);
            distance <= reach.squared(true)
                && (distance <= reach.squared(false) || is_visible(eyes, point))
        })
}
