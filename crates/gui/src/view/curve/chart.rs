//! Draws a curve, and changes it with the mouse.

use configuration::Curve;
use glam::Vec2;
use gpui::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, ContentMask, CursorStyle, Entity, Hitbox,
    HitboxBehavior, Hsla, IntoElement, LineCap, LineJoin, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, Styled,
    Window, canvas, div, fill, point, px, quad, size,
};

use super::MARGIN;
use super::state::{Aim, CurveState};
use crate::view::ClickGui;
use crate::view::theme::{Palette, mix};

const LINE_WIDTH: f32 = 2.0;
/// Of a point that the mouse is not at.
const RADIUS: f32 = 3.0;

pub(super) struct Chart {
    pub(super) gui: Entity<ClickGui>,
    pub(super) state: Entity<CurveState>,
    pub(super) palette: Palette,
    /// How much of its full size each point has, from 0 to 1.
    pub(super) grown: Vec<f32>,
    /// Whether the keys are for this chart, from 0 to 1.
    pub(super) focused: f32,
}

impl Chart {
    pub(super) fn element(self) -> impl IntoElement + Styled {
        let (state, palette) = (self.state.clone(), self.palette);
        canvas(
            move |bounds, window, cx| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                let plot = bounds.dilate(px(-MARGIN));
                (hitbox, numbers(&state, palette, plot, window, cx))
            },
            move |bounds, (hitbox, numbers), window, cx| {
                self.paint(bounds, &hitbox, window, cx);
                if let Some(mut numbers) = numbers {
                    numbers.paint(window, cx);
                }
            },
        )
    }

    fn paint(self, bounds: Bounds<Pixels>, hitbox: &Hitbox, window: &mut Window, cx: &App) {
        let plot = bounds.dilate(px(-MARGIN));
        let palette = self.palette;
        let curve = self.state.read(cx);
        self.paint_grid(plot, window);
        if curve.is_dragged() {
            let place = curve.place(plot, curve.points[curve.selected]);
            paint_cross(plot, place, palette.accent.opacity(0.35), window);
        }
        let mask = ContentMask {
            bounds: plot.dilate(px(LINE_WIDTH / 2.0)),
        };
        window.with_content_mask(Some(mask), |window| self.paint_line(curve, plot, window));

        let white = gpui::white();
        if let Some(Aim::New(point)) = curve.aim {
            let (ring, inside) = (palette.accent.opacity(0.5), white.opacity(0.5));
            paint_point(curve.place(plot, point), RADIUS, ring, inside, window);
        }
        for (index, (point, grown)) in curve.points.iter().zip(&self.grown).enumerate() {
            let (ring, inside) = if index == curve.selected {
                (white, palette.accent)
            } else {
                (palette.accent, white)
            };
            let radius = RADIUS + 1.5 * grown;
            paint_point(curve.place(plot, *point), radius, ring, inside, window);
        }

        if curve.is_dragged() {
            window.set_window_cursor_style(CursorStyle::ClosedHand);
        } else {
            let cursor = match curve.aim {
                Some(Aim::Point(_)) => CursorStyle::OpenHand,
                _ => CursorStyle::Crosshair,
            };
            window.set_cursor_style(cursor, hitbox);
        }
        self.listen(plot, hitbox, window);
    }

    fn paint_grid(&self, plot: Bounds<Pixels>, window: &mut Window) {
        let palette = self.palette;
        let border = mix(palette.border, palette.accent.opacity(0.6), self.focused);
        window.paint_quad(quad(
            plot,
            px(4.0),
            palette.control.opacity(0.5),
            px(1.0),
            border,
            BorderStyle::Solid,
        ));
        for part in [0.25, 0.5, 0.75] {
            let place = plot.origin + point(plot.size.width * part, plot.size.height * part);
            paint_cross(plot, place, palette.border.opacity(0.6), window);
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
        let zero = 0.0_f32.clamp(curve.y.scale.min, curve.y.scale.max);
        let base = |x: f32| place(Vec2::new(x, zero));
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
        let Self { gui, state, .. } = self;
        window.on_mouse_event({
            let (state, hitbox) = (state.clone(), hitbox.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && hitbox.is_hovered(window) {
                    // What is typed is for the point that has been selected.
                    gui.update(cx, ClickGui::finish_typing);
                    let is_fine = event.modifiers.shift;
                    state.update(cx, |state, cx| {
                        state.press(plot, event.position, event.button, is_fine);
                        cx.notify();
                    });
                }
            }
        });
        // A point is dragged wherever the mouse goes.
        window.on_mouse_event({
            let (state, hitbox) = (state.clone(), hitbox.clone());
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    let is_inside = hitbox.is_hovered(window);
                    state.update(cx, |state, cx| {
                        let before = state.aim;
                        let is_dropped = !event.dragging() && state.release();
                        let is_fine = event.modifiers.shift;
                        state.mouse_move(plot, event.position, is_inside, is_fine);
                        if is_dropped || state.is_dragged() || state.aim != before {
                            cx.notify();
                        }
                    });
                }
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase.capture() {
                state.update(cx, |state, cx| {
                    if state.release() {
                        cx.notify();
                    }
                });
            }
        });
    }
}

/// The numbers of the point at the mouse, above it or, if there is no room, below it.
fn numbers(
    state: &Entity<CurveState>,
    palette: Palette,
    plot: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    /// Between the middle of the point and the numbers.
    const GAP: f32 = 9.0;
    let curve = state.read(cx);
    let at = curve.aimed()?;
    let place = curve.place(plot, at);
    let text = format!("{}, {}", curve.x.plain(at.x), curve.y.plain(at.y));
    let mut numbers = div()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .bg(palette.popover.opacity(0.9))
        .text_color(palette.text)
        .child(text)
        .into_any_element();
    let size = numbers.layout_as_root(AvailableSpace::min_size(), window, cx);
    let above = place.y - px(GAP) - size.height;
    let top = if above < plot.top() {
        place.y + px(GAP)
    } else {
        above
    };
    let right = plot.right() - size.width;
    let left = (place.x - size.width / 2.0).min(right).max(plot.left());
    numbers.prepaint_at(point(left, top), window, cx);
    Some(numbers)
}

/// Two lines over the whole plot that cross at `place`.
fn paint_cross(plot: Bounds<Pixels>, place: Point<Pixels>, color: Hsla, window: &mut Window) {
    let line = |origin, size| fill(Bounds::new(origin, size), color);
    let across = point(plot.left(), place.y);
    window.paint_quad(line(across, size(plot.size.width, px(1.0))));
    let down = point(place.x, plot.top());
    window.paint_quad(line(down, size(px(1.0), plot.size.height)));
}

fn paint_point(center: Point<Pixels>, radius: f32, ring: Hsla, inside: Hsla, window: &mut Window) {
    paint_circle(center, radius + 1.5, ring, window);
    paint_circle(center, radius, inside, window);
}

fn paint_circle(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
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
