//! A number, like the one next to a slider. A click on it makes it a field to type in: Enter
//! or a click elsewhere takes what was typed, Escape does not.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, FocusHandle, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Subscription, Window, div, px, rgb,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::slider::SliderValue;
use gpui_component::{Sizable, h_flex};
use module::DynModule;

use super::ClickGui;
use super::editor::{Scale, exact, slider_json};
use super::theme::mix;

/// Where a typed number goes.
pub(super) type Take = Rc<dyn Fn(&mut ClickGui, SliderValue, &mut Context<ClickGui>)>;

/// A number that can be typed.
#[derive(Clone)]
pub(super) struct Number {
    pub(super) id: String,
    pub(super) value: SliderValue,
    pub(super) scale: Scale,
    pub(super) take: Take,
    /// Has the focus again afterwards.
    pub(super) focus: FocusHandle,
}

impl Number {
    fn parse(&self, text: &str) -> Option<SliderValue> {
        let is_range = matches!(self.value, SliderValue::Range(..));
        self.scale.parse(text, is_range)
    }
}

/// The number that is typed. There is only one at a time.
pub(super) struct Typing {
    number: Number,
    state: Entity<InputState>,
    _changes: Subscription,
}

impl ClickGui {
    /// The number of a slider with its unit, or the field to type it.
    pub(super) fn slider_number(
        &self,
        (module, path): (&Arc<dyn DynModule>, &str),
        value: SliderValue,
        suffix: Option<&str>,
        scale: Scale,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = format!("number-{}.{path}", module.name());
        let (module, path) = (module.clone(), path.to_owned());
        let take: Take = Rc::new(move |gui, value, _| {
            let value = slider_json(value, scale.whole);
            gui.actions.set(&module, &path, value);
        });
        let number = Number {
            id,
            value,
            scale,
            take,
            focus: self.focus.clone(),
        };
        let field = self.number(number, plain(value, true), false, window, cx);
        let suffix = suffix.map(str::trim);
        // Signs like % and ° belong closer to the number than words.
        let is_word = suffix.is_some_and(|suffix| suffix.starts_with(char::is_alphabetic));
        h_flex()
            .flex_none()
            .gap(px(if is_word { 5.0 } else { 2.0 }))
            .child(field)
            .when_some(suffix, |number, suffix| {
                let (suffix, color) = (suffix.to_owned(), self.palette.faint);
                number.child(div().text_color(color).child(suffix))
            })
            .into_any_element()
    }

    /// The number, which shows as `text` until it is typed. As a part of something that has a
    /// frame, it is smaller and has none.
    pub(super) fn number(
        &self,
        number: Number,
        text: String,
        is_part: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.palette;
        let id = number.id.clone();
        let typing = self.typing.as_ref().filter(|typing| typing.number.id == id);
        let typed = self
            .motion
            .switch(&format!("typed-{id}"), typing.is_some(), window);
        let hovered = self.motion.hover(&id, window);
        let is_wrong = typing.is_some_and(|typing| {
            let typed = typing.state.read(cx).value();
            typing.number.parse(&typed).is_none()
        });
        let line: Hsla = if is_wrong {
            rgb(0x00F0_5B5B).into()
        } else {
            palette.accent
        };
        let hover = palette.control_hover;
        let (border, background, color) = if is_part {
            (line.opacity(0.0), hover.opacity(0.0), palette.text)
        } else {
            (palette.border, palette.control, palette.muted)
        };
        // The field for a part has room for more, so that the rest of it stays in its place.
        let (height, size, padding, least) = if is_part {
            (16.0, 11.0, 4.0, 42.0)
        } else {
            (22.0, 12.0, 6.0, 24.0)
        };

        let content = match typing {
            Some(Typing { state, .. }) => {
                let length = state.read(cx).value().chars().count().min(18);
                #[allow(clippy::cast_precision_loss)]
                let width = (length as f32 * 0.625).mul_add(size, 8.0).max(least);
                let line = px(height - 2.0);
                div()
                    .flex_auto()
                    .min_w_0()
                    .w(px(width))
                    .child(
                        Input::new(state)
                            .xsmall()
                            .appearance(false)
                            .px_0()
                            .h(line)
                            .line_height(line)
                            .text_size(px(size)),
                    )
                    .into_any_element()
            }
            None => div().child(text).into_any_element(),
        };
        let field = h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .h(px(height))
            .px(px(padding))
            .rounded(px(if is_part { 5.0 } else { 6.0 }))
            .border_1()
            .border_color(mix(border, line, typed))
            .bg(mix(background, hover, hovered))
            .text_color(mix(color, palette.text, hovered.max(typed)))
            .cursor_text()
            .child(content);
        if typing.is_some() {
            field.capture_key_down(cx.listener(|gui, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && let Some(typing) = gui.typing.take()
                {
                    typing.number.focus.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
        } else {
            field.on_click(cx.listener(move |gui, _, window, cx| {
                gui.type_number(number.clone(), window, cx);
            }))
        }
    }

    pub(super) fn type_number(
        &mut self,
        number: Number,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        let text = plain(number.value, false);
        let state = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let changes = cx.subscribe_in(&state, window, {
            let focus = number.focus.clone();
            move |gui, _, event: &InputEvent, window, cx| {
                let is_entered = matches!(event, InputEvent::PressEnter { .. });
                if is_entered || matches!(event, InputEvent::Blur) {
                    gui.finish_typing(cx);
                }
                if is_entered {
                    focus.focus(window, cx);
                }
                cx.notify();
            }
        });
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.typing = Some(Typing {
            number,
            state,
            _changes: changes,
        });
        cx.notify();
    }

    pub(super) fn is_typing(&self, id: &str) -> bool {
        let typed = self.typing.as_ref();
        typed.is_some_and(|typing| typing.number.id == id)
    }

    /// Takes what is typed. What makes no sense changes nothing.
    pub(super) fn finish_typing(&mut self, cx: &mut Context<Self>) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        let typed = typing.number.parse(&typing.state.read(cx).value());
        if let Some(typed) = typed.filter(|typed| *typed != typing.number.value) {
            (typing.number.take)(self, typed, cx);
        }
        cx.notify();
    }
}

/// A number without its unit; `short` if two decimals are enough to read.
fn plain(value: SliderValue, short: bool) -> String {
    let show = |value: f32| {
        if short {
            ((value * 100.0).round() / 100.0).to_string()
        } else {
            value.to_string()
        }
    };
    match value {
        SliderValue::Single(value) => show(value),
        SliderValue::Range(start, end) => format!("{} – {}", show(start), show(end)),
    }
}

impl Scale {
    /// How far apart the steps are. Fine ones are the next power of ten that is clearly
    /// smaller.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn step(self, is_fine: bool) -> f32 {
        if is_fine {
            10_f64.powf((exact(self.step) / 4.0).log10().floor()) as f32
        } else {
            self.step
        }
    }

    /// The step from the lower limit that is closest to `value`. The upper limit is one, too.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn snap(self, value: f32, is_fine: bool) -> f32 {
        if value >= self.max {
            return self.max;
        }
        let (min, step) = (exact(self.min), exact(self.step(is_fine)));
        let steps = ((f64::from(value) - min) / step).round().max(0.0);
        (steps.mul_add(step, min) as f32).min(self.max)
    }

    /// `value` after some steps up, or down if there are less than 0.
    pub(super) fn moved(self, value: f32, steps: f32, is_fine: bool) -> f32 {
        self.snap(value + steps * self.step(is_fine), is_fine)
    }

    /// Reads what was typed, and keeps it within the limits. The ends of a range can be
    /// apart in any usual way: `1 – 2`, `1-2`, `1..2` or `1 2`; one number is both.
    fn parse(self, text: &str, is_range: bool) -> Option<SliderValue> {
        let number = |text: &str| {
            let number: f32 = text.trim().parse().ok()?;
            let number = if self.whole { number.round() } else { number };
            number.is_finite().then(|| number.clamp(self.min, self.max))
        };
        let text = text.trim().replace(',', ".").replace("..=", "..");
        if let Some(value) = number(&text) {
            return Some(if is_range {
                SliderValue::Range(value, value)
            } else {
                SliderValue::Single(value)
            });
        }
        if !is_range {
            return None;
        }
        let (start, end) = ["..", "–", " - "]
            .into_iter()
            .find_map(|between| text.split_once(between))
            .or_else(|| {
                // A minus after a digit does not belong to a number, and none does if there
                // are no negative ones.
                let is_between = |(at, char): &(usize, char)| {
                    let before = text[..*at].chars().next_back();
                    *char == '-' && before.is_some_and(|c| c.is_ascii_digit() || self.min >= 0.0)
                };
                let (at, _) = text.char_indices().find(is_between)?;
                Some((&text[..at], &text[at + 1..]))
            })
            .or_else(|| text.split_once(char::is_whitespace))?;
        let (start, end) = (number(start)?, number(end)?);
        Some(SliderValue::Range(start.min(end), start.max(end)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read() {
        let scale = Scale {
            min: -10.0,
            max: 20.0,
            step: 0.1,
            whole: false,
        };
        let single = |text| scale.parse(text, false);
        assert_eq!(single(" 1,25 "), Some(SliderValue::Single(1.25)));
        assert_eq!(single("-3"), Some(SliderValue::Single(-3.0)));
        assert_eq!(single("500"), Some(SliderValue::Single(20.0)));
        for wrong in ["", "fast", "1 2", "NaN", "inf"] {
            assert_eq!(single(wrong), None, "{wrong}");
        }
        let whole = Scale {
            whole: true,
            ..scale
        };
        assert_eq!(whole.parse("7.6", false), Some(SliderValue::Single(8.0)));
    }

    #[test]
    fn ranges_are_read() {
        let scale = Scale {
            min: -10.0,
            max: 20.0,
            step: 1.0,
            whole: true,
        };
        for text in [
            "8 – 12", "8-12", "8 - 12", "8..12", "8..=12", "8 12", "12-8",
        ] {
            let range = Some(SliderValue::Range(8.0, 12.0));
            assert_eq!(scale.parse(text, true), range, "{text}");
        }
        let negative = Some(SliderValue::Range(-5.0, -1.0));
        assert_eq!(scale.parse("-5--1", true), negative);
        assert_eq!(scale.parse("-5 -1", true), negative);
        let positive = Scale { min: 0.0, ..scale };
        let range = Some(SliderValue::Range(8.0, 12.0));
        assert_eq!(positive.parse("8 -12", true), range);
        assert_eq!(scale.parse("5", true), Some(SliderValue::Range(5.0, 5.0)));
        assert_eq!(scale.parse("8-", true), None);
    }
}
