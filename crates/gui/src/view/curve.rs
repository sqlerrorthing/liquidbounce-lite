//! The chart of a curve. A click adds a point, which can be dragged then, and a right click
//! removes one. There is always a point at each end.

use configuration::{AxisNode, Curve, NodeValue};
use glam::Vec2;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Context, CursorStyle, Entity, Hitbox,
    HitboxBehavior, IntoElement, LineCap, LineJoin, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, Styled,
    Window, canvas, div, fill, point, px, quad, size,
};
use gpui_component::{h_flex, v_flex};
use serde_json::{Value, json};

use super::ClickGui;
use super::theme::Palette;

const HEIGHT: f32 = 116.0;
/// Around the plot, for the points at its edges. A line of text is twice as high, so that the
/// numbers are next to these edges.
const MARGIN: f32 = 6.0;
const LINE_WIDTH: f32 = 2.0;
/// How close to a point the mouse has to be.
const REACH: f32 = 9.0;

/// A curve while its chart is there.
pub(super) struct CurveState {
    points: Vec<Vec2>,
    tension: f32,
    x: AxisNode,
    y: AxisNode,
    /// The point at the mouse.
    active: Option<usize>,
    /// How far it is from the mouse, while the button is down on it.
    grip: Option<Point<Pixels>>,
}

impl CurveState {
    /// `None` if the value is not a curve.
    pub(super) fn new(value: &NodeValue) -> Option<Self> {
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
            x: x.clone(),
            y: y.clone(),
            active: None,
            grip: None,
        })
    }

    pub(super) fn value(&self) -> Value {
        json!(self.points)
    }

    /// Where a point is in the plot.
    fn place(&self, plot: Bounds<Pixels>, at: Vec2) -> Point<Pixels> {
        let part = |axis: &AxisNode, at: f32| (at - axis.min) / (axis.max - axis.min);
        point(
            plot.left() + plot.size.width * part(&self.x, at.x),
            plot.bottom() - plot.size.height * part(&self.y, at.y),
        )
    }

    /// The point at a place in the plot, or the closest one, with round numbers.
    #[allow(clippy::cast_possible_truncation)]
    fn point(&self, plot: Bounds<Pixels>, at: Point<Pixels>) -> Vec2 {
        let value = |axis: &AxisNode, length: Pixels, at: Pixels| {
            let step = step(axis, length);
            let value = f64::from(axis.min + (axis.max - axis.min) * (at / length));
            let round = ((value / step).round() * step) as f32;
            round.clamp(axis.min, axis.max)
        };
        Vec2::new(
            value(&self.x, plot.size.width, at.x - plot.left()),
            value(&self.y, plot.size.height, plot.bottom() - at.y),
        )
    }

    const fn is_end(&self, index: usize) -> bool {
        index == 0 || index + 1 == self.points.len()
    }

    /// The mouse is somewhere. `is_inside` tells whether it is at the chart.
    fn mouse_move(&mut self, plot: Bounds<Pixels>, at: Point<Pixels>, is_inside: bool) {
        let Some((index, grip)) = self.active.zip(self.grip) else {
            let near = self.points.iter().enumerate().map(|(index, point)| {
                let distance = (self.place(plot, *point) - at).magnitude();
                (index, distance)
            });
            let nearest = near.min_by(|a, b| a.1.total_cmp(&b.1));
            let nearest = nearest.filter(|(_, distance)| is_inside && *distance <= REACH.into());
            self.active = nearest.map(|(index, _)| index);
            return;
        };
        if self.is_end(index) {
            self.points[index].y = self.point(plot, at + grip).y;
        } else {
            self.points.remove(index);
            self.insert(plot, at + grip);
        }
    }

    /// Adds a point between the ends, which becomes the active one.
    #[allow(clippy::cast_possible_truncation)]
    fn insert(&mut self, plot: Bounds<Pixels>, at: Point<Pixels>) {
        let mut point = self.point(plot, at);
        let step = step(&self.x, plot.size.width) as f32;
        point.x = point.x.clamp(self.x.min + step, self.x.max - step);
        let inner = 1..self.points.len() - 1;
        let after = self.points[inner.clone()].partition_point(|other| other.x <= point.x);
        let index = inner.start + after;
        self.points.insert(index, point);
        self.active = Some(index);
    }

    fn press(&mut self, plot: Bounds<Pixels>, at: Point<Pixels>, button: MouseButton) {
        // The mouse may not have moved since the chart has come.
        self.grip = None;
        self.mouse_move(plot, at, true);
        match (button, self.active) {
            (MouseButton::Left, Some(index)) => {
                self.grip = Some(self.place(plot, self.points[index]) - at);
            }
            (MouseButton::Left, None) => {
                self.insert(plot, at);
                self.grip = Some(Point::default());
            }
            (MouseButton::Right, Some(index)) if !self.is_end(index) => {
                self.points.remove(index);
                self.active = None;
            }
            _ => {}
        }
    }
}

/// The smallest step like 1, 2 or 5 that is at least a pixel on an axis of this `length`.
fn step(axis: &AxisNode, length: Pixels) -> f64 {
    let pixel = f64::from(axis.max - axis.min) / f64::from(length);
    let power = 10_f64.powf(pixel.log10().floor());
    let steps = [1.0, 2.0, 5.0].map(|digit| digit * power);
    let step = steps.into_iter().find(|step| *step >= pixel);
    step.unwrap_or(10.0 * power)
}

/// A number of an axis, with three digits.
#[allow(clippy::cast_possible_truncation)]
fn plain(axis: &AxisNode, value: f32) -> String {
    let unit = 10_f64.powf(f64::from((axis.max - axis.min) / 1000.0).log10().floor());
    (((f64::from(value) / unit).round() * unit) as f32).to_string()
}

impl ClickGui {
    /// The name of a curve, from which its chart folds out.
    pub(super) fn curve(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        state: &Entity<CurveState>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let curve = state.read(cx);
        let active = curve.active.map(|index| {
            let Vec2 { x, y } = curve.points[index];
            format!("{}, {}", plain(&curve.x, x), plain(&curve.y, y))
        });
        let active = div()
            .flex_none()
            .text_color(self.palette.muted)
            .children(active);
        let (row, open) = self.fold_row(id, label, description, true, active, window, cx);
        self.fold(id, row, open, window, || self.chart(id, state, window, cx))
    }

    fn chart(
        &self,
        id: &str,
        state: &Entity<CurveState>,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement {
        let CurveState {
            points,
            x,
            y,
            active,
            ..
        } = state.read(cx);
        let grown = (0..points.len()).map(|index| {
            let name = format!("point-{id}-{index}");
            self.motion.switch(&name, *active == Some(index), window)
        });
        let chart = Chart {
            state: state.clone(),
            palette: self.palette,
            grown: grown.collect(),
        };
        let is_named = !y.label.is_empty();
        let plot = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| chart.paint(bounds, &hitbox, window, cx),
        );
        h_flex()
            .w_full()
            .items_start()
            .gap_0p5()
            .pb_2()
            .text_size(px(10.0))
            .line_height(px(2.0 * MARGIN))
            .text_color(self.palette.faint)
            .child(
                v_flex()
                    .flex_none()
                    .h(px(HEIGHT))
                    .when(is_named, |numbers| numbers.mt(px(2.0 * MARGIN)))
                    .items_end()
                    .justify_between()
                    .child(plain(y, y.max))
                    .child(plain(y, y.min)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .when(is_named, |chart| {
                        chart.child(div().px(px(MARGIN)).child(y.label.clone()))
                    })
                    .child(plot.w_full().h(px(HEIGHT)))
                    .child(
                        h_flex()
                            .px(px(MARGIN))
                            .justify_between()
                            .child(plain(x, x.min))
                            .child(x.label.clone())
                            .child(plain(x, x.max)),
                    ),
            )
    }
}

/// Draws a curve, and changes it with the mouse.
struct Chart {
    state: Entity<CurveState>,
    palette: Palette,
    /// How much of its full size each point has, from 0 to 1.
    grown: Vec<f32>,
}

impl Chart {
    fn paint(self, bounds: Bounds<Pixels>, hitbox: &Hitbox, window: &mut Window, cx: &App) {
        let plot = bounds.dilate(px(-MARGIN));
        self.paint_grid(plot, window);
        let curve = self.state.read(cx);
        let mask = ContentMask {
            bounds: plot.dilate(px(LINE_WIDTH / 2.0)),
        };
        window.with_content_mask(Some(mask), |window| self.paint_line(curve, plot, window));
        for (point, grown) in curve.points.iter().zip(&self.grown) {
            let center = curve.place(plot, *point);
            let radius = 3.0 + 1.5 * grown;
            paint_circle(center, radius + 1.5, self.palette.accent, window);
            paint_circle(center, radius, gpui::white(), window);
        }

        let cursor = match (curve.active, curve.grip) {
            (Some(_), Some(_)) => CursorStyle::ClosedHand,
            (Some(_), None) => CursorStyle::OpenHand,
            _ => CursorStyle::Crosshair,
        };
        if curve.grip.is_some() {
            window.set_window_cursor_style(cursor);
        } else {
            window.set_cursor_style(cursor, hitbox);
        }
        self.listen(plot, hitbox, window);
    }

    fn paint_grid(&self, plot: Bounds<Pixels>, window: &mut Window) {
        let palette = self.palette;
        let line = |origin, size| fill(Bounds::new(origin, size), palette.border.opacity(0.6));
        let Bounds {
            origin,
            size: whole,
        } = plot;
        let background = palette.control.opacity(0.5);
        let (radius, border) = (px(4.0), px(1.0));
        window.paint_quad(quad(
            plot,
            radius,
            background,
            border,
            palette.border,
            BorderStyle::Solid,
        ));
        for part in [0.25, 0.5, 0.75] {
            let across = point(origin.x + whole.width * part, origin.y);
            window.paint_quad(line(across, size(px(1.0), whole.height)));
            let down = point(origin.x, origin.y + whole.height * part);
            window.paint_quad(line(down, size(whole.width, px(1.0))));
        }
    }

    fn paint_line(&self, curve: &CurveState, plot: Bounds<Pixels>, window: &mut Window) {
        let place = |point| curve.place(plot, point);
        let pieces = Curve::new(curve.points.iter().copied()).with_tension(curve.tension);
        let draw = |path: &mut PathBuilder| {
            for [_, leaving, arriving, end] in pieces.pieces() {
                path.cubic_bezier_to(place(end), place(leaving), place(arriving));
            }
        };
        let [first, .., last] = curve.points[..] else {
            return;
        };

        // What is between the curve and 0.
        let base = |x: f32| place(Vec2::new(x, 0.0_f32.clamp(curve.y.min, curve.y.max)));
        let mut area = PathBuilder::fill();
        area.move_to(base(first.x));
        area.line_to(place(first));
        draw(&mut area);
        area.line_to(base(last.x));
        area.close();
        if let Ok(area) = area.build() {
            window.paint_path(area, self.palette.accent.opacity(0.18));
        }

        let mut line = PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
            line_width: LINE_WIDTH,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..StrokeOptions::default()
        }));
        line.move_to(place(first));
        draw(&mut line);
        if let Ok(line) = line.build() {
            window.paint_path(line, self.palette.accent);
        }
    }

    fn listen(self, plot: Bounds<Pixels>, hitbox: &Hitbox, window: &mut Window) {
        window.on_mouse_event({
            let (state, hitbox) = (self.state.clone(), hitbox.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && hitbox.is_hovered(window) {
                    state.update(cx, |state, cx| {
                        state.press(plot, event.position, event.button);
                        cx.notify();
                    });
                }
            }
        });
        // A point is dragged wherever the mouse goes.
        window.on_mouse_event({
            let (state, hitbox) = (self.state.clone(), hitbox.clone());
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    let is_inside = hitbox.is_hovered(window);
                    state.update(cx, |state, cx| {
                        let before = state.active;
                        if !event.dragging() {
                            state.grip = None;
                        }
                        state.mouse_move(plot, event.position, is_inside);
                        if state.grip.is_some() || state.active != before {
                            cx.notify();
                        }
                    });
                }
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.capture() {
                self.state.update(cx, |state, cx| {
                    if state.grip.take().is_some() {
                        cx.notify();
                    }
                });
            }
        });
    }
}

fn paint_circle(
    center: Point<Pixels>,
    radius: f32,
    color: impl Into<gpui::Background>,
    window: &mut Window,
) {
    let side = point(px(radius), px(0.0));
    let radii = point(px(radius), px(radius));
    let mut circle = PathBuilder::fill();
    circle.move_to(center - side);
    circle.arc_to(radii, px(0.0), false, true, center + side);
    circle.arc_to(radii, px(0.0), false, true, center - side);
    circle.close();
    if let Ok(circle) = circle.build() {
        window.paint_path(circle, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_added_moved_and_removed() {
        let axis = |min, max| AxisNode {
            label: String::new(),
            min,
            max,
        };
        let mut curve = CurveState::new(&NodeValue::Curve {
            value: vec![Vec2::new(0.5, 90.0)],
            x: axis(0.0, 1.0),
            y: axis(-180.0, 180.0),
            tension: 0.4,
        })
        .expect("it is a curve");
        let plot = Bounds::new(point(px(10.0), px(20.0)), size(px(100.0), px(100.0)));
        // From the bottom left corner.
        let at = |x: f32, y: f32| point(plot.left() + px(x), plot.bottom() - px(y));
        let points = |curve: &CurveState| -> Vec<(f32, f32)> {
            curve.points.iter().map(|at| (at.x, at.y)).collect()
        };
        assert_eq!(points(&curve), [(0.0, 90.0), (0.5, 90.0), (1.0, 90.0)]);

        // A new point follows the mouse, also past another one.
        curve.press(plot, at(70.2, 49.0), MouseButton::Left);
        assert_eq!(points(&curve)[2], (0.7, -5.0));
        curve.mouse_move(plot, at(30.0, 100.0), true);
        let moved = [(0.0, 90.0), (0.3, 180.0), (0.5, 90.0), (1.0, 90.0)];
        assert_eq!(points(&curve), moved);
        // It stays in the plot, and between the ends.
        curve.mouse_move(plot, at(300.0, -50.0), false);
        assert_eq!(points(&curve)[2], (0.99, -180.0));
        curve.press(plot, at(99.0, 0.0), MouseButton::Right);
        let left = [(0.0, 90.0), (0.5, 90.0), (1.0, 90.0)];
        assert_eq!(points(&curve), left);

        // An end only goes up and down, and stays.
        curve.press(plot, at(97.0, 77.0), MouseButton::Left);
        assert_eq!(points(&curve), left, "it does not jump to the mouse");
        curve.mouse_move(plot, at(20.0, 52.0), true);
        assert_eq!(points(&curve)[2], (1.0, 0.0));
        curve.press(plot, at(100.0, 50.0), MouseButton::Right);
        assert_eq!(points(&curve).len(), 3);
    }
}
