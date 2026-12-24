//! The points of a curve while it is edited.

use configuration::{AxisNode, NodeValue};
use glam::Vec2;
use gpui::{Bounds, Keystroke, MouseButton, Pixels, Point, point, px};
use serde_json::{Value, json};

use crate::view::editor::Scale;

/// How close to a point the mouse has to be.
const REACH: f64 = 9.0;
/// How far the mouse has to go before a point follows. A click only selects it.
const DRAG: f32 = 3.0;

pub(super) struct Axis {
    pub(super) label: String,
    pub(super) scale: Scale,
}

impl Axis {
    fn new(node: &AxisNode) -> Self {
        Self {
            label: node.label.clone(),
            scale: Scale::new(node.min, node.max, node.step),
        }
    }

    /// A number of this axis, with three digits.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn plain(&self, value: f32) -> String {
        let Scale { min, max, .. } = self.scale;
        let unit = 10_f64.powf(f64::from((max - min) / 1000.0).log10().floor());
        (((f64::from(value) / unit).round() * unit) as f32).to_string()
    }
}

/// One of the two numbers of a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Coordinate {
    X,
    Y,
}

impl Coordinate {
    pub(super) const BOTH: [Self; 2] = [Self::X, Self::Y];

    pub(super) const fn of(self, point: Vec2) -> f32 {
        match self {
            Self::X => point.x,
            Self::Y => point.y,
        }
    }
}

/// What a click would change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Aim {
    Point(usize),
    /// It would add this point.
    New(Vec2),
}

/// Where the chart is in the window.
#[derive(Clone, Copy)]
pub(super) struct Area {
    pub(super) plot: Bounds<Pixels>,
    /// A point with its numbers next to it, and where both are.
    pub(super) label: Option<(usize, Bounds<Pixels>)>,
}

/// The mouse button is down on the selected point.
#[derive(Clone, Copy)]
struct Drag {
    /// Where the mouse was then.
    mouse: Point<Pixels>,
    /// Where the point was.
    from: Vec2,
}

/// A curve while its chart is there.
pub(in crate::view) struct CurveState {
    /// From left to right. There is always one at each end.
    pub(super) points: Vec<Vec2>,
    pub(super) tension: f32,
    pub(super) x: Axis,
    pub(super) y: Axis,
    /// The point that the keys are for.
    pub(super) selected: usize,
    pub(super) aim: Option<Aim>,
    drag: Option<Drag>,
    /// The keys have changed the selected point, and the mouse has not been at one since.
    is_marked: bool,
}

impl CurveState {
    /// `None` if the value is not a curve.
    pub(in crate::view) fn new(value: &NodeValue) -> Option<Self> {
        let NodeValue::Curve {
            value,
            x,
            y,
            tension,
        } = value
        else {
            return None;
        };
        let mut points = value.clone();
        // Beyond its points a curve is flat, so these change next to nothing.
        let height = |point: Option<&Vec2>| point.map_or(0.0, |point| point.y.clamp(y.min, y.max));
        if points.first().is_none_or(|first| first.x > x.min) {
            points.insert(0, Vec2::new(x.min, height(value.first())));
        }
        if points.last().is_none_or(|last| last.x < x.max) {
            points.push(Vec2::new(x.max, height(value.last())));
        }
        Some(Self {
            points,
            tension: *tension,
            x: Axis::new(x),
            y: Axis::new(y),
            selected: 0,
            aim: None,
            drag: None,
            is_marked: false,
        })
    }

    /// Something else has changed the curve.
    pub(in crate::view) fn set_value(&mut self, value: &NodeValue) {
        if let Some(curve) = Self::new(value) {
            let selected = self.selected.min(curve.points.len() - 1);
            *self = Self { selected, ..curve };
        }
    }

    pub(in crate::view) fn value(&self) -> Value {
        json!(self.points)
    }

    pub(super) const fn is_end(&self, index: usize) -> bool {
        index == 0 || index + 1 == self.points.len()
    }

    pub(super) const fn is_dragged(&self) -> bool {
        self.drag.is_some()
    }

    /// The point whose numbers show: the one at the mouse, also if it would only be added, or
    /// the one that the keys have changed.
    pub(super) fn labelled(&self, is_typed: bool, has_focus: bool) -> Option<Aim> {
        if is_typed || (self.is_marked && has_focus) {
            Some(Aim::Point(self.selected))
        } else {
            self.aim
        }
    }

    pub(super) fn at(&self, aim: Aim) -> Option<Vec2> {
        match aim {
            Aim::Point(index) => self.points.get(index).copied(),
            Aim::New(point) => Some(point),
        }
    }

    /// Whether the points next to this one are higher.
    pub(super) fn is_lowest(&self, at: Vec2) -> bool {
        let before = self.points.iter().rfind(|other| other.x < at.x);
        let after = self.points.iter().find(|other| other.x > at.x);
        before.into_iter().chain(after).all(|other| other.y > at.y)
    }

    /// Where a point is in the plot.
    pub(super) fn place(&self, plot: Bounds<Pixels>, at: Vec2) -> Point<Pixels> {
        let part = |axis: &Axis, at: f32| {
            let Scale { min, max, .. } = axis.scale;
            (at - min) / (max - min)
        };
        point(
            plot.left() + plot.size.width * part(&self.x, at.x),
            plot.bottom() - plot.size.height * part(&self.y, at.y),
        )
    }

    /// The point at a place in the plot, or the closest one, on the steps of the axes.
    fn point(&self, plot: Bounds<Pixels>, at: Point<Pixels>, is_fine: bool) -> Vec2 {
        let value = |axis: &Axis, part: f32| {
            let Scale { min, max, .. } = axis.scale;
            axis.scale.snap(min + (max - min) * part, is_fine)
        };
        let point = Vec2::new(
            value(&self.x, (at.x - plot.left()) / plot.size.width),
            value(&self.y, (plot.bottom() - at.y) / plot.size.height),
        );
        self.between_ends(point, self.x.scale.step(is_fine))
    }

    /// The point, but at least this far from both ends.
    fn between_ends(&self, point: Vec2, gap: f32) -> Vec2 {
        let Scale { min, max, .. } = self.x.scale;
        let gap = gap.min((max - min) / 2.0);
        Vec2::new(point.x.max(min + gap).min(max - gap), point.y)
    }

    /// The mouse is somewhere. `is_inside` tells whether it is at the chart.
    pub(super) fn mouse_move(
        &mut self,
        Area { plot, label }: Area,
        at: Point<Pixels>,
        is_inside: bool,
        is_fine: bool,
    ) {
        if let Some(Drag { mouse, from }) = self.drag {
            let by = at - mouse;
            let mut to = self.point(plot, self.place(plot, from) + by, is_fine);
            // Typed numbers are not on a step, and stay if the other one is changed.
            if by.x.abs() < px(DRAG) {
                to.x = from.x;
            }
            if by.y.abs() < px(DRAG) {
                to.y = from.y;
            }
            self.move_to(to);
            self.aim = Some(Aim::Point(self.selected));
            return;
        }
        let near = self.points.iter().enumerate().map(|(index, point)| {
            let distance = (self.place(plot, *point) - at).magnitude();
            (index, distance)
        });
        let nearest = near.min_by(|a, b| a.1.total_cmp(&b.1));
        let nearest = nearest.filter(|(_, distance)| is_inside && *distance <= REACH);
        // The mouse can go on from a point to its numbers.
        let labelled = label.filter(|(_, label)| label.contains(&at));
        let index = nearest
            .map(|(index, _)| index)
            .or(labelled.map(|(index, _)| index));
        self.aim = match index {
            Some(index) => Some(Aim::Point(index)),
            None => is_inside.then(|| Aim::New(self.point(plot, at, is_fine))),
        };
        self.is_marked &= index.is_none();
    }

    pub(super) fn press(
        &mut self,
        area: Area,
        at: Point<Pixels>,
        button: MouseButton,
        is_fine: bool,
    ) {
        // The mouse may not have moved since the chart has come.
        self.drag = None;
        self.mouse_move(area, at, true, is_fine);
        self.is_marked = false;
        match (button, self.aim) {
            (MouseButton::Left, Some(aim)) => {
                match aim {
                    Aim::Point(index) => self.selected = index,
                    Aim::New(point) => self.add(point),
                }
                self.aim = Some(Aim::Point(self.selected));
                self.drag = Some(Drag {
                    mouse: at,
                    from: self.points[self.selected],
                });
            }
            (MouseButton::Right, Some(Aim::Point(index))) if !self.is_end(index) => {
                self.selected = index;
                self.remove();
            }
            _ => {}
        }
    }

    /// Returns whether a point was held.
    pub(super) fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// Returns whether the key is for the chart.
    pub(super) fn key(&mut self, keystroke: &Keystroke) -> bool {
        let steps = match keystroke.key.as_str() {
            "left" => Vec2::NEG_X,
            "right" => Vec2::X,
            "down" => Vec2::NEG_Y,
            "up" => Vec2::Y,
            "delete" | "backspace" => {
                self.remove();
                self.is_marked = true;
                return true;
            }
            _ => return false,
        };
        let is_fine = keystroke.modifiers.shift;
        let mut point = self.points[self.selected];
        if steps.x == 0.0 {
            point.y = self.y.scale.moved(point.y, steps.y, is_fine);
        } else {
            point.x = self.x.scale.moved(point.x, steps.x, is_fine);
            point = self.between_ends(point, self.x.scale.step(is_fine));
        }
        self.move_to(point);
        self.mark();
        true
    }

    /// Shows the numbers of the selected point, wherever the mouse is.
    fn mark(&mut self) {
        self.aim = None;
        self.is_marked = true;
    }

    /// Removes the selected point and selects the next one. An end stays.
    pub(super) fn remove(&mut self) {
        if !self.is_end(self.selected) {
            self.points.remove(self.selected);
            self.selected = self.selected.min(self.points.len() - 2);
        }
        self.aim = None;
        self.drag = None;
    }

    /// Moves the selected point, also past others. An end only goes up and down.
    #[allow(clippy::float_cmp)]
    fn move_to(&mut self, to: Vec2) {
        let is_end = self.is_end(self.selected);
        let point = &mut self.points[self.selected];
        if is_end || point.x == to.x {
            point.y = to.y;
        } else {
            self.points.remove(self.selected);
            self.insert(to);
        }
    }

    /// Adds a point, or moves the one that is there at the same `x`.
    #[allow(clippy::float_cmp)]
    fn add(&mut self, point: Vec2) {
        let there = self.points.iter().position(|other| other.x == point.x);
        if let Some(there) = there {
            self.selected = there;
            self.move_to(point);
        } else {
            self.insert(point);
        }
    }

    /// Puts a point between the ends, where its `x` belongs, and selects it.
    fn insert(&mut self, point: Vec2) {
        let inner = 1..self.points.len() - 1;
        let after = self.points[inner.clone()].partition_point(|other| other.x <= point.x);
        self.selected = inner.start + after;
        self.points.insert(self.selected, point);
    }

    pub(super) const fn axis(&self, coordinate: Coordinate) -> &Axis {
        match coordinate {
            Coordinate::X => &self.x,
            Coordinate::Y => &self.y,
        }
    }

    /// The limits of a number of a point. `None` if it is fixed.
    pub(super) fn limits(&self, index: usize, coordinate: Coordinate) -> Option<Scale> {
        match coordinate {
            Coordinate::X if self.is_end(index) => None,
            Coordinate::X => {
                let Scale { min, max, .. } = self.x.scale;
                let gap = (max - min) / 1000.0;
                Some(Scale {
                    min: min + gap,
                    max: max - gap,
                    ..self.x.scale
                })
            }
            Coordinate::Y => Some(self.y.scale),
        }
    }

    /// Sets a number of the selected point, which may be between two steps.
    pub(super) fn set(&mut self, coordinate: Coordinate, value: f32) {
        let mut point = self.points[self.selected];
        match coordinate {
            Coordinate::X => point.x = value,
            Coordinate::Y => point.y = value,
        }
        self.move_to(point);
        self.mark();
    }

    /// Goes on from a number of the selected point to the one that comes after it, or before
    /// it, which selects another point if need be. Without one, that is the first of the point.
    pub(super) fn next(&mut self, typed: Option<Coordinate>, is_back: bool) -> Coordinate {
        self.mark();
        let count = self.points.len();
        match (typed, is_back) {
            (Some(Coordinate::X), false) => return Coordinate::Y,
            (Some(Coordinate::Y), true) if !self.is_end(self.selected) => return Coordinate::X,
            (Some(_), true) => {
                self.selected = self.selected.checked_sub(1).unwrap_or(count - 1);
                return Coordinate::Y;
            }
            (Some(Coordinate::Y), false) => self.selected = (self.selected + 1) % count,
            (None, _) => {}
        }
        // An end has only a `y`.
        if self.is_end(self.selected) {
            Coordinate::Y
        } else {
            Coordinate::X
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, size};

    use super::*;

    const LEFT: MouseButton = MouseButton::Left;

    /// Its steps are 0.05 and 15.
    fn curve(points: &[(f32, f32)]) -> CurveState {
        let axis = |min, max, step| AxisNode {
            label: String::new(),
            min,
            max,
            step: Some(step),
        };
        let value = NodeValue::Curve {
            value: points.iter().copied().map(Into::into).collect(),
            x: axis(0.0, 1.0, 0.05),
            y: axis(-180.0, 180.0, 15.0),
            tension: 0.4,
        };
        CurveState::new(&value).expect("it is a curve")
    }

    /// The chart without the numbers of a point.
    fn area() -> Area {
        let origin = point(px(10.0), px(20.0));
        Area {
            plot: Bounds::new(origin, size(px(100.0), px(100.0))),
            label: None,
        }
    }

    /// From the bottom left corner of the plot.
    fn at(x: f32, y: f32) -> Point<Pixels> {
        area().plot.bottom_left() + point(px(x), px(-y))
    }

    fn points(curve: &CurveState) -> Vec<(f32, f32)> {
        curve.points.iter().map(|at| (at.x, at.y)).collect()
    }

    #[test]
    fn points_are_added_moved_and_removed() {
        let start = [(0.0, 90.0), (0.5, 90.0), (1.0, 90.0)];
        let mut curve = curve(&start[1..2]);
        assert_eq!(points(&curve), start);

        // A new point follows the mouse, also past another one.
        curve.press(area(), at(71.0, 48.0), LEFT, false);
        assert_eq!((points(&curve)[2], curve.selected), ((0.7, 0.0), 2));
        curve.mouse_move(area(), at(31.0, 98.0), true, false);
        let moved = [(0.0, 90.0), (0.3, 180.0), (0.5, 90.0), (1.0, 90.0)];
        assert_eq!((points(&curve), curve.selected), (moved.into(), 1));
        // With finer steps, too. It stays in the plot, and between the ends.
        curve.mouse_move(area(), at(33.1, 60.0), true, true);
        assert_eq!(points(&curve)[1], (0.32, 43.0));
        curve.mouse_move(area(), at(300.0, -50.0), false, false);
        assert_eq!(points(&curve)[2], (0.95, -180.0));
        curve.release();
        curve.press(area(), at(95.0, 0.0), MouseButton::Right, false);
        assert_eq!((points(&curve), curve.selected), (start.into(), 1));

        // An end only goes up and down, and stays. A click does not move it.
        curve.press(area(), at(97.0, 77.0), LEFT, false);
        curve.mouse_move(area(), at(98.0, 75.0), true, false);
        assert_eq!((points(&curve), curve.selected), (start.into(), 2));
        curve.mouse_move(area(), at(20.0, 52.0), true, false);
        assert_eq!(points(&curve)[2], (1.0, 0.0));
        curve.release();
        curve.press(area(), at(100.0, 50.0), MouseButton::Right, false);
        assert_eq!(points(&curve).len(), 3);

        // There is one point for an `x`. A typed one stays while only the `y` changes.
        curve.press(area(), at(50.0, 20.0), LEFT, false);
        assert_eq!(points(&curve)[1..], [(0.5, -105.0), (1.0, 0.0)]);
        curve.release();
        curve.set(Coordinate::X, 0.52);
        curve.press(area(), at(52.0, 20.0), LEFT, false);
        curve.mouse_move(area(), at(53.0, 50.0), true, false);
        assert_eq!(points(&curve)[1..], [(0.52, 0.0), (1.0, 0.0)]);
    }

    #[test]
    fn keys_are_for_the_selected_point() {
        let press = |curve: &mut CurveState, key: &str, shift| {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::none()
            };
            curve.key(&Keystroke {
                modifiers,
                key: key.to_owned(),
                key_char: None,
            })
        };
        let mut curve = curve(&[(0.0, 0.0), (0.42, 10.0), (0.5, 0.0), (1.0, 0.0)]);
        curve.selected = 1;
        // It goes on to the next step, without a change of the other number.
        assert!(press(&mut curve, "up", false));
        assert_eq!(points(&curve)[1], (0.42, 30.0));
        press(&mut curve, "right", false);
        assert_eq!(points(&curve)[1], (0.45, 30.0));
        press(&mut curve, "left", true);
        press(&mut curve, "down", true);
        assert_eq!(points(&curve)[1], (0.44, 29.0));
        for _ in 0..3 {
            press(&mut curve, "right", false);
        }
        assert_eq!((points(&curve)[2], curve.selected), ((0.6, 29.0), 2));

        // Another one is selected then, until only the ends are left.
        for left in [3, 2, 2] {
            assert!(press(&mut curve, "delete", false));
            assert_eq!(curve.points.len(), left);
        }
        press(&mut curve, "right", false);
        press(&mut curve, "up", false);
        assert_eq!(points(&curve), [(0.0, 15.0), (1.0, 0.0)]);
        assert!(!press(&mut curve, "escape", false));
    }

    #[test]
    fn numbers_are_typed_one_after_the_other() {
        use Coordinate::{X, Y};
        let mut curve = curve(&[(0.0, 0.0), (0.2, 0.0), (0.4, 0.0), (1.0, 0.0)]);
        curve.selected = 1;
        curve.set(X, 0.625);
        curve.set(Y, 7.5);
        assert_eq!((points(&curve)[2], curve.selected), ((0.625, 7.5), 2));
        // An end has no `x` of its own.
        assert!(curve.limits(2, X).is_some() && curve.limits(3, X).is_none());
        let mut next = |typed, is_back| (curve.next(typed, is_back), curve.selected);
        assert_eq!(next(None, false), (X, 2));
        assert_eq!(next(Some(X), false), (Y, 2));
        assert_eq!(next(Some(Y), false), (Y, 3));
        assert_eq!(next(Some(Y), false), (Y, 0));
        assert_eq!(next(Some(Y), false), (X, 1));
        assert_eq!(next(Some(X), true), (Y, 0));
        assert_eq!(next(Some(Y), true), (Y, 3));
        assert_eq!(next(Some(Y), true), (Y, 2));
        assert_eq!(next(Some(Y), true), (X, 2));
    }

    #[test]
    fn numbers_show_at_one_point() {
        let mut curve = curve(&[(0.0, 0.0), (0.5, 0.0), (1.0, 0.0)]);
        let label = Bounds::new(at(20.0, 80.0), size(px(60.0), px(30.0)));
        let area = Area {
            label: Some((1, label)),
            ..area()
        };
        // From a point, the mouse gets to its numbers. These are in front of the chart.
        curve.mouse_move(area, at(50.0, 50.0), true, false);
        assert_eq!(curve.labelled(false, false), Some(Aim::Point(1)));
        curve.mouse_move(area, at(25.0, 75.0), false, false);
        assert_eq!(curve.labelled(false, false), Some(Aim::Point(1)));
        curve.mouse_move(area, at(90.0, 75.0), true, false);
        assert!(matches!(curve.labelled(false, false), Some(Aim::New(_))));
        curve.mouse_move(area, at(90.0, 175.0), false, false);
        assert_eq!(curve.labelled(false, false), None);

        // Those of a point that was changed by a key stay until the mouse is at one.
        curve.selected = 1;
        curve.set(Coordinate::Y, 15.0);
        curve.mouse_move(area, at(90.0, 75.0), true, false);
        assert_eq!(curve.labelled(false, true), Some(Aim::Point(1)));
        curve.mouse_move(area, at(0.0, 50.0), true, false);
        assert_eq!(curve.labelled(false, true), Some(Aim::Point(0)));
        assert_eq!(curve.labelled(true, true), Some(Aim::Point(1)));
    }
}
