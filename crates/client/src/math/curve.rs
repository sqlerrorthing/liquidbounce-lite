use glam::Vec2;

/// How much the curve is bent at its points.
const TENSION: f32 = 0.4;

/// The height at `x` of the smooth curve that Chart.js draws through `points`, which are
/// sorted by their `x`. Before the first and after the last one it is flat.
/// LiquidBounce's `CurveUtil`.
pub(crate) fn curve_at(points: &[Vec2], x: f32) -> f32 {
    let next = points.partition_point(|point| point.x < x);
    let Some(&end) = points.get(next) else {
        return points.last().map_or(0.0, |last| last.y);
    };
    if next == 0 || end.x <= x {
        return end.y;
    }
    let start = points[next - 1];
    let t = (x - start.x) / (end.x - start.x);
    if points.len() == 2 {
        return start.y + (end.y - start.y) * t;
    }
    let before = points[next.saturating_sub(2)];
    let [_, leaving] = control_points(before, start, end);
    let arriving = match points.get(next + 1) {
        Some(&after) => control_points(start, end, after)[0],
        None => end,
    };
    let s = 1.0 - t;
    s * s * s * start.y
        + 3.0 * s * s * t * leaving.y
        + 3.0 * s * t * t * arriving.y
        + t * t * t * end.y
}

/// The points that a Bézier curve arrives from at `point`, and that it leaves to.
fn control_points(before: Vec2, point: Vec2, after: Vec2) -> [Vec2; 2] {
    let (left, right) = (before.distance(point), point.distance(after));
    let whole = left + right;
    if whole == 0.0 {
        return [point; 2];
    }
    let direction = (after - before) * TENSION / whole;
    [point - direction * left, point + direction * right]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_through_its_points_without_a_kink() {
        let points = [(0.0, 0.0), (0.25, 90.0), (0.5, 0.0), (1.0, -180.0)].map(Vec2::from);
        for point in points {
            assert_eq!(curve_at(&points, point.x), point.y);
        }
        assert_eq!(curve_at(&points, -1.0), 0.0);
        assert_eq!(curve_at(&points, 2.0), -180.0);

        let step = 1.0e-3;
        for point in &points[1..3] {
            let slope = |x: f32| (curve_at(&points, x + step) - curve_at(&points, x)) / step;
            let (left, right) = (slope(point.x - step), slope(point.x));
            assert!((left - right).abs() < 10.0, "{left} and {right}");
        }
    }

    #[test]
    fn two_points_make_a_line() {
        let points = [Vec2::ZERO, Vec2::new(1.0, 100.0)];
        assert_eq!(curve_at(&points, 0.25), 25.0);
    }
}
