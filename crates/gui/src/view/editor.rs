//! The controls that keep a state of their own: sliders, text fields, color pickers and
//! curves.

use std::sync::Arc;

use configuration::{Node, NodeValue, Values};
use gpui::{App, AppContext, Context, Entity, FocusHandle, Hsla, Rgba, Subscription, Window};
use gpui_component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::slider::{SliderEvent, SliderState, SliderValue};
use module::DynModule;
use serde_json::{Value, json};

use super::ClickGui;
use super::curve::CurveState;
use crate::model::Actions;

/// Limits of a number that can be put on a slider.
#[derive(Clone, Copy)]
pub(super) struct Scale {
    pub(super) min: f32,
    pub(super) max: f32,
    pub(super) step: f32,
    pub(super) whole: bool,
}

impl Scale {
    /// Of a number that is not a whole one. Without a step there are about a hundred, of a
    /// round size.
    pub(super) fn new(min: f32, max: f32, step: Option<f32>) -> Self {
        let round = || 10_f32.powf(((max - min) / 100.0).log10().round());
        Self {
            min,
            max,
            step: step.filter(|step| *step > 0.0).unwrap_or_else(round),
            whole: false,
        }
    }
}

/// The control for a setting and the value both agreed on last. When the module's
/// differs from that, something else changed it, and the control has to follow.
pub(super) struct Editor {
    pub(super) control: Control,
    value: Value,
    /// What the setting is at first, if it can be reset.
    default: Option<NodeValue>,
    _changes: Subscription,
}

#[derive(Clone)]
pub(super) enum Control {
    Slider(Entity<SliderState>, Scale),
    Text(Entity<InputState>),
    Color(Entity<ColorPickerState>),
    /// The focus is for the keys that move a point.
    Curve(Entity<CurveState>, FocusHandle),
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn scale(value: &NodeValue) -> Option<Scale> {
    match *value {
        NodeValue::Int { min, max, step, .. } | NodeValue::IntRange { min, max, step, .. } => {
            Some(Scale {
                min: min? as f32,
                max: max? as f32,
                step: step.unwrap_or(1).max(1) as f32,
                whole: true,
            })
        }
        NodeValue::Float { min, max, step, .. } | NodeValue::FloatRange { min, max, step, .. } => {
            let step = step.map(|step| step as f32);
            Some(Scale::new(min? as f32, max? as f32, step))
        }
        _ => None,
    }
    .filter(|scale| scale.max > scale.min)
}

/// Without the noise a conversion to `f64` would add: 0.1 stays 0.1.
pub(super) fn exact(value: f32) -> f64 {
    value.to_string().parse().unwrap_or_else(|_| value.into())
}

#[allow(clippy::cast_possible_truncation)]
fn number(value: f32, whole: bool) -> Value {
    if whole {
        json!(value.round() as i64)
    } else {
        json!(exact(value))
    }
}

pub(super) fn slider_json(value: SliderValue, whole: bool) -> Value {
    match value {
        SliderValue::Single(value) => number(value, whole),
        SliderValue::Range(start, end) => {
            json!({"start": number(start, whole), "end": number(end, whole)})
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn slider_value(value: &NodeValue) -> Option<SliderValue> {
    Some(match *value {
        NodeValue::Int { value, .. } => SliderValue::Single(value as f32),
        NodeValue::Float { value, .. } => SliderValue::Single(value as f32),
        NodeValue::IntRange { value, .. } => SliderValue::Range(value[0] as f32, value[1] as f32),
        NodeValue::FloatRange { value, .. } => SliderValue::Range(value[0] as f32, value[1] as f32),
        _ => return None,
    })
}

/// What a text field shows for a value, or `None` if the value is not edited as text.
fn text(value: &NodeValue) -> Option<String> {
    Some(match value {
        NodeValue::Int { value, .. } => value.to_string(),
        NodeValue::Float { value, .. } => value.to_string(),
        NodeValue::IntRange { value, .. } => format!("{}..{}", value[0], value[1]),
        NodeValue::FloatRange { value, .. } => format!("{}..{}", value[0], value[1]),
        NodeValue::Text { value, .. } => value.clone(),
        _ => return None,
    })
}

/// Reads what was typed for a value like `like`.
fn parse(text: &str, like: &NodeValue) -> Option<Value> {
    fn range<T: std::str::FromStr + PartialOrd + Into<Value>>(text: &str) -> Option<Value> {
        let (start, end) = text.split_once("..")?;
        let start: T = start.trim().parse().ok()?;
        let end: T = end.trim().trim_start_matches('=').parse().ok()?;
        (start <= end).then(|| json!({"start": start.into(), "end": end.into()}))
    }
    let decimal = text.trim().replace(',', ".");
    match like {
        NodeValue::Int { .. } => text.trim().parse::<i64>().ok().map(Value::from),
        NodeValue::Float { .. } => decimal
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map(Value::from),
        NodeValue::IntRange { .. } => range::<i64>(text),
        NodeValue::FloatRange { .. } => range::<f64>(&decimal),
        NodeValue::Text { .. } => Some(text.into()),
        _ => None,
    }
}

fn parse_color(text: &str) -> Option<Hsla> {
    Rgba::try_from(text).ok().map(Into::into)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn color_json(color: Hsla) -> Value {
    let Rgba { r, g, b, a } = color.into();
    let [r, g, b, a] = [r, g, b, a].map(|channel| (channel * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}").into()
}

/// The value in the form the controls give it.
fn current(value: &NodeValue) -> Value {
    match (scale(value), slider_value(value), value) {
        (Some(scale), Some(value), _) => slider_json(value, scale.whole),
        (_, _, NodeValue::Color { value }) => parse_color(value).map_or(Value::Null, color_json),
        _ => CurveState::new(value)
            .map(|curve| curve.value())
            .or_else(|| text(value).map(Value::from))
            .unwrap_or_default(),
    }
}

impl Editor {
    /// `None` if the setting's control needs no state.
    pub(super) fn new(
        module: &Arc<dyn DynModule>,
        path: &str,
        node: &Node,
        actions: &Actions,
        window: &mut Window,
        cx: &mut Context<ClickGui>,
    ) -> Option<Self> {
        let key = (module.name(), path.to_owned());
        let set = {
            let (module, actions) = (module.clone(), actions.clone());
            move |gui: &mut ClickGui, shown: Value, value: Value| {
                if let Some(editor) = gui.editors.get_mut(&key) {
                    if editor.value == shown {
                        return;
                    }
                    editor.value = shown;
                }
                actions.set(&module, &key.1, value);
            }
        };

        let (control, changes) = if let Some(scale) = scale(&node.value) {
            let value = slider_value(&node.value)?;
            let state = cx.new(|_| {
                SliderState::new()
                    .min(scale.min)
                    .max(scale.max)
                    .step(scale.step)
                    .default_value(value)
            });
            let changes = cx.subscribe(&state, move |gui, _, event: &SliderEvent, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                let value = slider_json(*value, scale.whole);
                set(gui, value.clone(), value);
                cx.notify();
            });
            (Control::Slider(state, scale), changes)
        } else if let NodeValue::Color { value } = &node.value {
            let color = parse_color(value)?;
            let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
            let changes = cx.subscribe(&state, move |gui, _, event: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(color) = event;
                if let Some(color) = color {
                    let value = color_json(*color);
                    set(gui, value.clone(), value);
                    cx.notify();
                }
            });
            (Control::Color(state), changes)
        } else if let Some(state) = CurveState::new(&node.value) {
            let state = cx.new(|_| state);
            let changes = cx.observe(&state, move |gui, state, cx| {
                let value = state.read(cx).value();
                set(gui, value.clone(), value);
                cx.notify();
            });
            (Control::Curve(state, cx.focus_handle()), changes)
        } else {
            let value = text(&node.value)?;
            let like = node.value.clone();
            let state = cx.new(|cx| InputState::new(window, cx).default_value(value));
            let changes = cx.subscribe_in(
                &state,
                window,
                move |gui, state, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let typed = state.read(cx).value();
                        if let Some(value) = parse(&typed, &like) {
                            set(gui, typed.to_string().into(), value);
                        }
                    }
                    // Back to the module's value, if what was typed made no sense.
                    InputEvent::Blur | InputEvent::PressEnter { .. } => gui.refresh(window, cx),
                    InputEvent::Focus => {}
                },
            );
            (Control::Text(state), changes)
        };
        Some(Self {
            control,
            value: current(&node.value),
            default: None,
            _changes: changes,
        })
    }

    /// Looks up what the setting is at first. That can be another value in another mode.
    pub(super) fn find_default(&mut self, module: &Arc<dyn DynModule>, path: &str) {
        if matches!(self.control, Control::Curve(..)) {
            self.default = module.default_value(path);
        }
    }

    /// The value that resets the setting, unless it has that already.
    pub(super) fn reset(&self) -> Option<Value> {
        let default = self.default.as_ref()?;
        let is_changed = current(default) != self.value;
        is_changed.then(|| json!(Values(default)))
    }

    /// Shows the module's value, unless it is the one the control has set.
    pub(super) fn sync(&mut self, node: &Node, window: &mut Window, cx: &mut App) {
        let value = current(&node.value);
        match &self.control {
            Control::Text(state) => {
                // While typing, "1." or "01" is as good as "1".
                let shown = state.read(cx).value();
                let is_same = parse(&shown, &node.value).is_some_and(|typed| {
                    text(&node.value).and_then(|text| parse(&text, &node.value)) == Some(typed)
                });
                if !is_same && let Some(text) = text(&node.value) {
                    state.update(cx, |state, cx| state.set_value(text, window, cx));
                }
            }
            _ if self.value == value => return,
            Control::Slider(state, _) => {
                if let Some(value) = slider_value(&node.value) {
                    state.update(cx, |state, cx| state.set_value(value, window, cx));
                }
            }
            Control::Color(state) => {
                if let NodeValue::Color { value } = &node.value
                    && let Some(color) = parse_color(value)
                {
                    state.update(cx, |state, cx| state.set_value(color, window, cx));
                }
            }
            Control::Curve(state, _) => {
                state.update(cx, |state, _| state.set_value(&node.value));
            }
        }
        self.value = value;
    }
}

#[cfg(test)]
mod tests {
    use configuration::NodeValue;
    use serde_json::json;

    use super::{color_json, current, parse, parse_color};

    fn float(value: f64, max: Option<f64>) -> NodeValue {
        NodeValue::Float {
            value,
            min: Some(0.0),
            max,
            step: None,
            suffix: None,
        }
    }

    #[test]
    fn typed_numbers_are_read() {
        assert_eq!(parse(" 1,5 ", &float(0.0, None)), Some(json!(1.5)));
        assert_eq!(parse("fast", &float(0.0, None)), None);
        let range = NodeValue::IntRange {
            value: [1, 2],
            min: None,
            max: None,
            step: None,
            suffix: None,
        };
        assert_eq!(parse("3..5", &range), Some(json!({"start": 3, "end": 5})));
        assert_eq!(parse("5..3", &range), None);
    }

    #[test]
    fn a_slider_does_not_add_noise() {
        assert_eq!(current(&float(f64::from(0.1_f32), Some(1.0))), json!(0.1));
    }

    #[test]
    fn colors_keep_their_value() {
        for color in ["#4677FFFF", "#00000080", "#FFFFFFFF", "#12345678"] {
            assert_eq!(parse_color(color).map(color_json), Some(json!(color)));
        }
    }
}
