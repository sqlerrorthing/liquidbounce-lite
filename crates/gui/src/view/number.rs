//! The number next to a slider. A click on it makes it a field to type in: Enter or a click
//! elsewhere takes what was typed, Escape does not.

use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
    rgb,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::slider::SliderValue;
use gpui_component::{Sizable, h_flex};
use module::DynModule;

use super::ClickGui;
use super::editor::{Scale, slider_json};
use crate::theme::mix;

const HEIGHT: f32 = 22.0;

/// The number that is typed. There is only one at a time.
pub(super) struct Typing {
    id: String,
    state: Entity<InputState>,
    _changes: Subscription,
}

impl ClickGui {
    /// `value` with its unit, or the field to type it.
    pub(super) fn number(
        &self,
        (module, path): (&Arc<dyn DynModule>, &str),
        value: SliderValue,
        suffix: Option<&str>,
        scale: Scale,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let id = format!("number-{}.{path}", module.name());
        let typing = self.typing.as_ref().filter(|typing| typing.id == id);
        let typed = self
            .motion
            .switch(&format!("typed-{id}"), typing.is_some(), window);
        let hovered = self.motion.hover(&id, window);
        let is_range = matches!(value, SliderValue::Range(..));
        let is_wrong = typing.is_some_and(|typing| {
            scale
                .parse(&typing.state.read(cx).value(), is_range)
                .is_none()
        });
        let line: Hsla = if is_wrong {
            rgb(0x00F0_5B5B).into()
        } else {
            palette.accent
        };

        let content = match typing {
            Some(Typing { state, .. }) => {
                let length = state.read(cx).value().chars().count().min(18);
                #[allow(clippy::cast_precision_loss)]
                let width = (length as f32).mul_add(7.5, 8.0).max(24.0);
                div()
                    .w(px(width))
                    .child(
                        Input::new(state)
                            .xsmall()
                            .appearance(false)
                            .px_0()
                            .text_size(px(12.0)),
                    )
                    .into_any_element()
            }
            None => div().child(plain(value, true)).into_any_element(),
        };
        let field = h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id.clone(), cx))
            .h(px(HEIGHT))
            .px_1p5()
            .rounded(px(6.0))
            .border_1()
            .border_color(mix(palette.border, line, typed))
            .bg(mix(palette.control, palette.control_hover, hovered))
            .text_color(mix(palette.muted, palette.text, hovered.max(typed)))
            .cursor_text()
            .child(content);
        let field = if typing.is_some() {
            field.capture_key_down(cx.listener(|gui, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    gui.typing = None;
                    gui.focus.focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
        } else {
            let (module, path) = (module.clone(), path.to_owned());
            field.on_click(cx.listener(move |gui, _, window, cx| {
                gui.type_number((&module, &path), &id, value, scale, window, cx);
            }))
        };
        let suffix = suffix.map(str::trim);
        // Signs like % and ° belong closer to the number than words.
        let is_word = suffix.is_some_and(|suffix| suffix.starts_with(char::is_alphabetic));
        h_flex()
            .flex_none()
            .gap(px(if is_word { 5.0 } else { 2.0 }))
            .child(field)
            .when_some(suffix, |number, suffix| {
                let suffix = suffix.to_owned();
                number.child(div().text_color(palette.faint).child(suffix))
            })
            .into_any_element()
    }

    fn type_number(
        &mut self,
        (module, path): (&Arc<dyn DynModule>, &str),
        id: &str,
        value: SliderValue,
        scale: Scale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(plain(value, false)));
        let is_range = matches!(value, SliderValue::Range(..));
        let (module, path) = (module.clone(), path.to_owned());
        let changes = cx.subscribe_in(
            &state,
            window,
            move |gui, state, event: &InputEvent, window, cx| {
                let is_entered = matches!(event, InputEvent::PressEnter { .. });
                if is_entered || matches!(event, InputEvent::Blur) {
                    gui.typing = None;
                    // What makes no sense changes nothing.
                    let typed = scale.parse(&state.read(cx).value(), is_range);
                    if let Some(typed) = typed.filter(|typed| *typed != value) {
                        let typed = slider_json(typed, scale.whole);
                        gui.actions.set(&module, &path, typed);
                    }
                    if is_entered {
                        gui.focus.focus(window, cx);
                    }
                }
                cx.notify();
            },
        );
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.typing = Some(Typing {
            id: id.to_owned(),
            state,
            _changes: changes,
        });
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
