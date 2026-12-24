//! A curve as a chart, on which its points are changed.
//!
//! A click adds a point or selects one, which can be dragged then, and a right click removes
//! one. Points go in the steps of the axes, or in finer ones with Shift. Next to a point are
//! its numbers, and a click on one types it.

mod chart;
mod state;

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Styled, Window, div, px,
};
use gpui_component::input::{IndentInline, OutdentInline};
use gpui_component::slider::SliderValue;
use gpui_component::{h_flex, v_flex};

use super::ClickGui;
use super::number::Number;
use chart::{Chart, Label};
use state::{Aim, Coordinate};

pub(super) use state::CurveState;

const HEIGHT: f32 = 140.0;
/// Around the plot, for the points at its edges. A line of text is twice as high, so that the
/// numbers are next to these edges.
const MARGIN: f32 = 6.0;

/// A curve that shows as a chart.
#[derive(Clone)]
struct Shown {
    id: String,
    state: Entity<CurveState>,
    /// For the keys that move a point.
    focus: FocusHandle,
}

impl Shown {
    /// The name of the field of a number.
    fn field(&self, coordinate: Coordinate) -> String {
        format!("{coordinate:?}-{}", self.id)
    }

    /// A number of a point, to type it. `None` if it is fixed.
    fn number(&self, index: usize, coordinate: Coordinate, cx: &App) -> Option<Number> {
        let curve = self.state.read(cx);
        let state = self.state.clone();
        Some(Number {
            id: self.field(coordinate),
            value: SliderValue::Single(coordinate.of(*curve.points.get(index)?)),
            scale: curve.limits(index, coordinate)?,
            take: Rc::new(move |_, value, cx| {
                state.update(cx, |state, cx| {
                    state.set(coordinate, value.end());
                    cx.notify();
                });
            }),
            focus: self.focus.clone(),
        })
    }
}

impl ClickGui {
    /// The name of a curve, from which its chart folds out, and a control next to it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn curve(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        control: impl IntoElement,
        (state, focus): (&Entity<CurveState>, &FocusHandle),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let curve = Shown {
            id: id.to_owned(),
            state: state.clone(),
            focus: focus.clone(),
        };
        let (row, open) = self.fold_row(id, label, description, true, control, window, cx);
        self.fold(id, row, open, window, || self.chart(&curve, window, cx))
    }

    /// The number of the curve that is typed.
    fn typed(&self, curve: &Shown) -> Option<Coordinate> {
        let is_typed = |coordinate: &Coordinate| self.is_typing(&curve.field(*coordinate));
        Coordinate::BOTH.into_iter().find(is_typed)
    }

    fn chart(
        &self,
        curve: &Shown,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let state = curve.state.read(cx);
        let grown = (0..state.points.len()).map(|index| {
            let name = format!("point-{}-{index}", curve.id);
            let is_aimed = state.aim == Some(Aim::Point(index));
            self.motion.switch(&name, is_aimed, window)
        });
        let grown = grown.collect();
        let is_typed = self.typed(curve).is_some();
        let has_focus = is_typed || curve.focus.is_focused(window);
        let labelled = state.labelled(is_typed, has_focus);
        let focused = format!("chart-{}", curve.id);
        let chart = Chart {
            gui: cx.entity(),
            state: curve.state.clone(),
            palette: self.palette,
            grown,
            focused: self.motion.switch(&focused, has_focus, window),
            label: labelled.and_then(|aim| self.label(curve, aim, window, cx)),
        };
        let plot = div()
            .w_full()
            .h(px(HEIGHT))
            // A click gives it the focus.
            .track_focus(&curve.focus)
            .on_key_down({
                let curve = curve.clone();
                cx.listener(move |gui, event: &KeyDownEvent, window, cx| {
                    // What is typed is not for the chart.
                    if !curve.focus.is_focused(window) {
                        return;
                    }
                    let key = &event.keystroke;
                    let is_used = if matches!(key.key.as_str(), "enter" | "tab") {
                        gui.type_next(&curve, false, window, cx);
                        true
                    } else {
                        curve.state.update(cx, |state, cx| {
                            let is_used = state.key(key);
                            if is_used {
                                cx.notify();
                            }
                            is_used
                        })
                    };
                    if is_used {
                        cx.stop_propagation();
                    }
                })
            })
            .child(chart.element().size_full());

        let CurveState { x, y, .. } = curve.state.read(cx);
        let is_named = !y.label.is_empty();
        h_flex()
            .w_full()
            .pb_2()
            .items_start()
            .gap_0p5()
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
                    .child(y.plain(y.scale.max))
                    .child(y.plain(y.scale.min)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .when(is_named, |chart| {
                        chart.child(div().px(px(MARGIN)).child(y.label.clone()))
                    })
                    .child(plot)
                    .child(
                        h_flex()
                            .px(px(MARGIN))
                            .justify_between()
                            .child(x.plain(x.scale.min))
                            .child(x.label.clone())
                            .child(x.plain(x.scale.max)),
                    ),
            )
    }

    /// The numbers of a point, to type them there. Those of one that would only be added just
    /// show.
    fn label(
        &self,
        curve: &Shown,
        aim: Aim,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Label> {
        let palette = self.palette;
        let at = curve.state.read(cx).at(aim)?;
        let index = match aim {
            Aim::Point(index) => Some(index),
            Aim::New(_) => None,
        };
        let [x, y] = Coordinate::BOTH.map(|coordinate| {
            let axis = curve.state.read(cx).axis(coordinate);
            let text = axis.plain(coordinate.of(at));
            match index.and_then(|index| curve.number(index, coordinate, cx)) {
                Some(number) => self
                    .number(number, text, true, window, cx)
                    .into_any_element(),
                None => div()
                    .px(px(5.0))
                    .text_color(palette.muted)
                    .child(text)
                    .into_any_element(),
            }
        });
        let label = h_flex()
            .rounded(px(6.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.popover)
            .shadow_md()
            .text_size(px(11.0))
            .line_height(px(16.0))
            .child(x)
            .child(div().w_px().h(px(8.0)).bg(palette.border))
            .child(y);

        let tab = |is_back| {
            let curve = curve.clone();
            move |gui: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                gui.type_next(&curve, is_back, window, cx);
            }
        };
        let (next, previous) = (tab(false), tab(true));
        let state = curve.state.clone();
        let label = label.when_some(index, |label, index| {
            label
                // The chart below does not see the mouse.
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    state.update(cx, |state, cx| {
                        state.selected = index;
                        cx.notify();
                    });
                })
                .on_action(cx.listener(move |gui, _: &IndentInline, window, cx| {
                    next(gui, window, cx);
                }))
                .on_action(cx.listener(move |gui, _: &OutdentInline, window, cx| {
                    previous(gui, window, cx);
                }))
        });
        Some(Label {
            aim,
            numbers: label.into_any_element(),
        })
    }

    /// Goes on from the number that is typed to the next one, which may be that of the next
    /// point, or to the one before.
    fn type_next(
        &mut self,
        curve: &Shown,
        is_back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self.typed(curve);
        self.finish_typing(cx);
        let next = curve.state.update(cx, |state, cx| {
            cx.notify();
            state.next(typed, is_back)
        });
        let selected = curve.state.read(cx).selected;
        if let Some(number) = curve.number(selected, next, cx) {
            self.type_number(number, window, cx);
        }
    }
}
