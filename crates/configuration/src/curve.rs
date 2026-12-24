//! Curves; LiquidBounce's `curve(...)`.

use std::ops::RangeInclusive;

use events::EventListener;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{AxisNode, Field, Kind, NodeValue, Setting, Value};

/// A smooth line through some points, with one `y` for each `x`; LiquidBounce's
/// `CurveValue`. A GUI shows it as a chart with points to drag.
///
/// ```
/// use configuration::{Axis, Config, Curve};
///
/// #[derive(Config)]
/// struct Nametags {
///     #[config(
///         x = Axis::new("Distance", 0.0..=200.0).with_step(10.0),
///         y = Axis::new("Scale", 0.25..=4.0),
///         default = Curve::new([(0.0, 1.0), (200.0, 2.0)])
///     )]
///     scale: Curve,
/// }
///
/// let tags = Nametags::default();
/// assert_eq!(tags.scale.at(100.0), 1.5);
/// assert_eq!(tags.scale.at(500.0), 2.0);
/// assert_eq!(serde_json::to_string(&tags.scale).unwrap(), "[[0.0,1.0],[200.0,2.0]]");
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<Vec2>", into = "Vec<Vec2>")]
pub struct Curve {
    /// Sorted by their `x`.
    points: Vec<Vec2>,
    tension: f32,
}

impl Curve {
    const TENSION: f32 = 0.4;

    /// The curve through `points`, in any order. Without any it is 0 everywhere.
    pub fn new<P: Into<Vec2>>(points: impl IntoIterator<Item = P>) -> Self {
        let mut points: Vec<Vec2> = points.into_iter().map(Into::into).collect();
        points.sort_by(|a, b| a.x.total_cmp(&b.x));
        Self {
            points,
            tension: Self::TENSION,
        }
    }

    /// Changes how much the neighbors of a point bend the curve there, from 0 to 1. It is
    /// 0.4 otherwise.
    pub fn with_tension(mut self, tension: f32) -> Self {
        self.tension = tension;
        self
    }

    /// The points, from left to right.
    pub fn points(&self) -> &[Vec2] {
        &self.points
    }

    /// The `y` at `x`. Before the first and after the last point the curve is flat.
    pub fn at(&self, x: f32) -> f32 {
        let next = self.points.partition_point(|point| point.x < x);
        let Some(end) = self.points.get(next) else {
            return self.points.last().map_or(0.0, |last| last.y);
        };
        if next == 0 || end.x <= x {
            return end.y;
        }
        let [start, leaving, arriving, end] = self.piece(next);
        let t = (x - start.x) / (end.x - start.x);
        let s = 1.0 - t;
        s * s * s * start.y
            + 3.0 * s * s * t * leaving.y
            + 3.0 * s * t * t * arriving.y
            + t * t * t * end.y
    }

    /// What the curve is made of, for drawing it: a cubic Bézier curve from each point to
    /// the next one.
    pub fn pieces(&self) -> impl Iterator<Item = [Vec2; 4]> {
        (1..self.points.len()).map(|next| self.piece(next))
    }

    /// The piece that ends at the point `next`. Its `x` goes evenly from one point to the
    /// other, and its `y` is that of the splines of Chart.js, as in LiquidBounce's
    /// `CurveUtil`.
    fn piece(&self, next: usize) -> [Vec2; 4] {
        let points = &self.points;
        let (start, end) = (points[next - 1], points[next]);
        let third = (end - start) / 3.0;
        let (mut leaving, mut arriving) = (start + third, end - third);
        // Two points make a line.
        if points.len() > 2 {
            let before = points[next.saturating_sub(2)];
            leaving.y = self.bend(before, start, end)[1];
            arriving.y = match points.get(next + 1) {
                Some(&after) => self.bend(start, end, after)[0],
                None => end.y,
            };
        }
        [start, leaving, arriving, end]
    }

    /// The heights that the curve arrives from at `point`, and that it leaves to.
    fn bend(&self, before: Vec2, point: Vec2, after: Vec2) -> [f32; 2] {
        let (left, right) = (before.distance(point), point.distance(after));
        let whole = left + right;
        if whole == 0.0 {
            return [point.y; 2];
        }
        let slope = (after.y - before.y) * self.tension / whole;
        [point.y - slope * left, point.y + slope * right]
    }
}

impl Default for Curve {
    fn default() -> Self {
        Self::from(Vec::new())
    }
}

impl From<Vec<Vec2>> for Curve {
    fn from(points: Vec<Vec2>) -> Self {
        Self::new(points)
    }
}

impl From<Curve> for Vec<Vec2> {
    fn from(curve: Curve) -> Self {
        curve.points
    }
}

/// What an axis of a [`Curve`] stands for, and how far it goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    pub label: &'static str,
    pub range: RangeInclusive<f32>,
    /// The steps in which a GUI moves the points; the default is up to the GUI.
    pub step: Option<f32>,
}

impl Axis {
    const UNIT: Self = Self::new("", 0.0..=1.0);

    pub const fn new(label: &'static str, range: RangeInclusive<f32>) -> Self {
        Self {
            label,
            range,
            step: None,
        }
    }

    pub const fn with_step(mut self, step: f32) -> Self {
        self.step = Some(step);
        self
    }

    fn clamp(&self, value: f32) -> f32 {
        value.clamp(*self.range.start(), *self.range.end())
    }

    fn node(&self) -> AxisNode {
        AxisNode {
            label: self.label.to_owned(),
            min: *self.range.start(),
            max: *self.range.end(),
            step: self.step,
        }
    }
}

/// Options of a [`Curve`]. An axis that is not set goes from 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveOptions {
    pub x: Option<Axis>,
    pub y: Option<Axis>,
}

impl CurveOptions {
    pub const NONE: Self = Self { x: None, y: None };

    fn of(field: &Field) -> [&'static Axis; 2] {
        let options: &'static Self = field.options().unwrap_or(&Self::NONE);
        [&options.x, &options.y].map(|axis| axis.as_ref().unwrap_or(&Axis::UNIT))
    }
}

impl Setting for Curve {
    type Options = CurveOptions;
    const OPTIONS: CurveOptions = CurveOptions::NONE;
}

impl EventListener for Curve {}

impl Value for Curve {
    fn kind(&self) -> Kind {
        Kind::Curve
    }

    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        let curve: Self = erased_serde::deserialize(deserializer)?;
        self.points = curve.points;
        self.normalize(field);
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        let [x, y] = CurveOptions::of(field).map(Axis::node);
        NodeValue::Curve {
            value: self.points.clone(),
            x,
            y,
            tension: self.tension,
        }
    }

    fn normalize(&mut self, field: &Field) {
        let [x, y] = CurveOptions::of(field);
        for point in &mut self.points {
            *point = Vec2::new(x.clamp(point.x), y.clamp(point.y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_through_its_points_without_a_kink() {
        let curve = Curve::new([(0.5, 0.0), (0.0, 0.0), (0.25, 90.0), (1.0, -180.0)]);
        for point in curve.points() {
            assert_eq!(curve.at(point.x), point.y);
        }
        assert_eq!(curve.at(-1.0), 0.0);
        assert_eq!(curve.at(2.0), -180.0);

        let step = 1.0e-3;
        for point in &curve.points()[1..3] {
            let slope = |x: f32| (curve.at(x + step) - curve.at(x)) / step;
            let (left, right) = (slope(point.x - step), slope(point.x));
            assert!((left - right).abs() < 10.0, "{left} and {right}");
        }
    }

    #[test]
    fn has_the_heights_of_the_original() {
        // From LiquidBounce's `CurveUtilTest`.
        let line = Curve::new([(0.0, 0.0), (10.0, 100.0)]);
        let curve = Curve::new([(0.0, 0.0), (1.0, 10.0), (2.0, 20.0)]).with_tension(0.5);
        for (curve, x, y) in [
            (&line, 2.5, 25.0),
            (&curve, 0.5, 5.0),
            (&curve, 1.5, 16.875),
        ] {
            assert!((curve.at(x) - y).abs() < 1.0e-5, "{}", curve.at(x));
        }
    }
}
