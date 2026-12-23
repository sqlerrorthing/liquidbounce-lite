//! A curve: its chart, and below that the numbers of the point that is selected.
//!
//! A click on the chart adds a point or selects one, which can be dragged then, and a right
//! click removes one. Points go in the steps of the axes, or in finer ones with Shift.

mod chart;
mod state;

use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Entity, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::{IndentInline, OutdentInline};
use gpui_component::slider::SliderValue;
use gpui_component::{h_flex, v_flex};

use super::ClickGui;
use super::number::{self, Number, Take};
use chart::Chart;
use state::{Aim, Coordinate};

pub(super) use state::CurveState;

const HEIGHT: f32 = 140.0;
/// Around the plot, for the points at its edges. A line of text is twice as high, so that the
/// numbers are next to these edges.
const MARGIN: f32 = 6.0;

/// The name of the field of a number, for the curve `id`.
fn field(id: &str, coordinate: Coordinate) -> String {
    format!("{coordinate:?}-{id}")
}

/// Gives what is typed to the point that is selected then.
fn take(state: &Entity<CurveState>, coordinate: Coordinate) -> Take {
    let state = state.clone();
    Rc::new(move |_, value, cx| {
        state.update(cx, |state, cx| {
            state.set(coordinate, value.end());
            cx.notify();
        });
    })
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
        let (row, open) = self.fold_row(id, label, description, true, control, window, cx);
        self.fold(id, row, open, window, || {
            v_flex()
                .w_full()
                .gap_1p5()
                .pb_2()
                .child(self.chart(id, state, focus, window, cx))
                .child(self.coordinates(id, state, window, cx))
        })
    }

    fn chart(
        &self,
        id: &str,
        state: &Entity<CurveState>,
        focus: &FocusHandle,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let CurveState {
            points, x, y, aim, ..
        } = state.read(cx);
        let grown = (0..points.len()).map(|index| {
            let name = format!("point-{id}-{index}");
            let is_aimed = *aim == Some(Aim::Point(index));
            self.motion.switch(&name, is_aimed, window)
        });
        let (chart_id, is_focused) = (format!("chart-{id}"), focus.is_focused(window));
        let chart = Chart {
            gui: cx.entity(),
            state: state.clone(),
            palette: self.palette,
            grown: grown.collect(),
            focused: self.motion.switch(&chart_id, is_focused, window),
        };
        let keys = state.clone();
        let plot = div()
            .w_full()
            .h(px(HEIGHT))
            // A click gives it the focus.
            .track_focus(focus)
            .on_key_down(move |event, _, cx| {
                keys.update(cx, |state, cx| {
                    if state.key(&event.keystroke) {
                        cx.stop_propagation();
                        cx.notify();
                    }
                });
            })
            .child(chart.element().size_full());

        let is_named = !y.label.is_empty();
        h_flex()
            .w_full()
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

    /// The numbers of the selected point, to type them, and an icon that removes it.
    fn coordinates(
        &self,
        id: &str,
        state: &Entity<CurveState>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let faint = self.palette.faint;
        let fields = [Coordinate::X, Coordinate::Y].map(|coordinate| {
            let curve = state.read(cx);
            let (value, axis) = curve.get(coordinate);
            let text = axis.plain(value);
            let number = match curve.limits(coordinate) {
                Some(scale) => {
                    let value = SliderValue::Single(value);
                    let (id, take) = (field(id, coordinate), take(state, coordinate));
                    self.number(id, Number { value, scale }, text, take, window, cx)
                        .flex_1()
                        .min_w_0()
                        .into_any_element()
                }
                None => h_flex()
                    .flex_1()
                    .h(px(number::HEIGHT))
                    .px(px(7.0))
                    .text_color(faint)
                    .child(text)
                    .into_any_element(),
            };
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().text_color(faint).child(format!("{coordinate:?}")))
                .child(number)
        });

        let curve = state.read(cx);
        let is_inner = !curve.is_end(curve.selected);
        let (icon, does) = ("icons/trash.svg", "Remove the point (Delete)");
        let remove = self
            .icon_button(format!("remove-{id}"), icon, does, is_inner, window, cx)
            .when(is_inner, |icon| {
                let state = state.clone();
                icon.on_click(cx.listener(move |gui, _, _, cx| {
                    gui.finish_typing(cx);
                    state.update(cx, |state, cx| {
                        state.remove();
                        cx.notify();
                    });
                }))
            });
        let tab = |is_back| {
            let (id, state) = (id.to_owned(), state.clone());
            move |gui: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                gui.type_next(&id, &state, is_back, window, cx);
            }
        };
        let (next, previous) = (tab(false), tab(true));
        h_flex()
            .w_full()
            .gap_1p5()
            .text_size(px(12.0))
            .on_action(cx.listener(move |gui, _: &IndentInline, window, cx| next(gui, window, cx)))
            .on_action(cx.listener(move |gui, _: &OutdentInline, window, cx| {
                previous(gui, window, cx);
            }))
            .children(fields)
            .child(remove)
    }

    /// Goes on from the number that is typed to the next one, which may be that of the next
    /// point, or to the one before.
    fn type_next(
        &mut self,
        id: &str,
        state: &Entity<CurveState>,
        is_back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_x = self.is_typing(&field(id, Coordinate::X));
        self.finish_typing(cx);
        let next = state.update(cx, |state, cx| {
            cx.notify();
            state.next(if is_x { Coordinate::X } else { Coordinate::Y }, is_back)
        });
        let curve = state.read(cx);
        let value = SliderValue::Single(curve.get(next).0);
        if let Some(scale) = curve.limits(next) {
            let (id, take) = (field(id, next), take(state, next));
            self.type_number(id, Number { value, scale }, take, window, cx);
        }
    }
}
