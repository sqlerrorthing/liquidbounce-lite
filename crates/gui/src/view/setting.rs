//! A module's settings, a row for each.

use std::sync::Arc;
use std::time::Duration;

use configuration::{Node, NodeValue};
use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, Animation, AnimationExt, AnyElement, Context, Div, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, ease_out_quint, px,
};
use gpui_component::color_picker::ColorPicker;
use gpui_component::input::{Input, InputState};
use gpui_component::slider::Slider;
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::DynModule;
use serde_json::{Value, json};

use super::editor::{Control, slider_label};
use super::hint::hint;
use super::theme::mix;
use super::{ClickGui, join};
use crate::model::title;

impl ClickGui {
    pub(super) fn settings(
        &self,
        module: &Arc<dyn DynModule>,
        prefix: &str,
        nodes: &[Node],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        nodes
            .iter()
            .filter(|node| node.visible)
            .map(|node| self.setting(module, &join(prefix, &node.name), node, window, cx))
            .collect()
    }

    fn setting(
        &self,
        module: &Arc<dyn DynModule>,
        path: &str,
        node: &Node,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = module.name();
        let id = format!("{name}.{path}");
        let label = title(&node.name);
        let description = node.description.as_deref();
        match &node.value {
            NodeValue::Bool { value } => {
                let switch = self.switch(id.clone(), *value, module, path.to_owned(), cx);
                self.row(&id, &label, description, switch)
            }
            NodeValue::Toggle { enabled, fields } => {
                let switch = self.switch(id.clone(), *enabled, module, join(path, "enabled"), cx);
                let fold = format!("nested-{id}");
                let shown = self.motion.fold(&fold, *enabled, window);
                let row = self.row(&id, &label, description, switch);
                if shown <= 0.0 {
                    return row;
                }
                let nested = self.nested(self.settings(module, path, fields, window, cx));
                let nested = self.motion.wrap(&fold, shown, nested);
                v_flex()
                    .w_full()
                    .child(row)
                    .child(nested)
                    .into_any_element()
            }
            NodeValue::Group { fields } => {
                let nested = self.nested(self.settings(module, path, fields, window, cx));
                let row = self.row(&id, &label, description, div());
                v_flex()
                    .w_full()
                    .child(row)
                    .child(nested)
                    .into_any_element()
            }
            NodeValue::Choice { value, choices } | NodeValue::Mode { value, choices, .. } => {
                let options = choices.iter().map(|choice| {
                    let (module, path, choice) = (module.clone(), path.to_owned(), choice.clone());
                    self.option(
                        format!("{id}.{choice}"),
                        title(&choice),
                        *value == choice,
                        window,
                        cx,
                    )
                    .on_click(cx.listener(move |gui, _, _, _| {
                        gui.actions.select(&module, &path, choice.clone());
                    }))
                });
                let options = self.options(options);
                let nested = self.settings(module, path, node.value.fields(), window, cx);
                let choice = self.stacked(&id, &label, description, None, options);
                if nested.is_empty() {
                    return choice;
                }
                // Those of another choice fade in.
                let nested = self.nested(nested).with_animation(
                    SharedString::from(format!("nested-{id}-{value}")),
                    Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                    |nested, shown| nested.opacity(shown).mt(px(-6.0) * (1.0 - shown)),
                );
                v_flex()
                    .w_full()
                    .child(choice)
                    .child(nested)
                    .into_any_element()
            }
            NodeValue::MultiChoice { value, choices, .. } => {
                let options = choices.iter().map(|choice| {
                    let selected = value.contains(choice);
                    let mut changed = value.clone();
                    if selected {
                        changed.retain(|other| other != choice);
                    } else {
                        changed.push(choice.clone());
                    }
                    let (module, path) = (module.clone(), path.to_owned());
                    self.option(
                        format!("{id}.{choice}"),
                        title(choice),
                        selected,
                        window,
                        cx,
                    )
                    .on_click(cx.listener(move |gui, _, _, _| {
                        gui.actions.set(&module, &path, json!(changed));
                    }))
                });
                self.stacked(&id, &label, description, None, self.options(options))
            }
            NodeValue::List { items } => {
                let list = self.list(&id, module, path, items, window, cx);
                self.stacked(&id, &label, description, None, list)
            }
            NodeValue::Int { suffix, .. }
            | NodeValue::Float { suffix, .. }
            | NodeValue::IntRange { suffix, .. }
            | NodeValue::FloatRange { suffix, .. } => {
                self.editor((name, path), &label, description, suffix.as_deref(), cx)
            }
            NodeValue::Text { .. } | NodeValue::Color { .. } => {
                self.editor((name, path), &label, description, None, cx)
            }
            other => self.row(&id, &label, description, self.read_only(other)),
        }
    }

    /// A name on the left and a control on the right.
    pub(super) fn row(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        control: impl IntoElement,
    ) -> AnyElement {
        let row = h_flex()
            .id(SharedString::from(format!("row-{id}")))
            .w_full()
            .min_h(px(32.0))
            .py_1()
            .gap_2()
            .text_size(px(12.0))
            .child(div().flex_1().min_w_0().truncate().child(label.to_owned()))
            .child(control);
        match description {
            Some(description) => hint(row, description.to_owned(), self.palette),
            None => row,
        }
        .into_any_element()
    }

    /// A name, with the value on the right if the control does not show it, and the control
    /// below.
    fn stacked(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        value: Option<String>,
        control: impl IntoElement,
    ) -> AnyElement {
        let value = div()
            .flex_none()
            .text_color(self.palette.muted)
            .children(value);
        v_flex()
            .w_full()
            .pb_1p5()
            .child(self.row(id, label, description, value))
            .child(control)
            .into_any_element()
    }

    /// The settings that belong to another one, to go below its row.
    fn nested(&self, settings: Vec<AnyElement>) -> Div {
        v_flex()
            .w_full()
            .when(!settings.is_empty(), |nested| {
                nested
                    .pl_2p5()
                    .border_l_2()
                    .border_color(self.palette.border)
            })
            .children(settings)
    }

    fn switch(
        &self,
        id: String,
        checked: bool,
        module: &Arc<dyn DynModule>,
        path: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let module = module.clone();
        Switch::new(SharedString::from(id))
            .small()
            .checked(checked)
            .on_change(cx.listener(move |gui, checked: &bool, _, _| {
                gui.actions.set(&module, &path, json!(*checked));
            }))
    }

    /// Something to pick, among [`options`](Self::options).
    fn option(
        &self,
        id: String,
        label: String,
        selected: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.palette;
        let on = self.motion.switch(&format!("on-{id}"), selected, window);
        let hovered = self.motion.hover(&id, window);
        h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .h(px(22.0))
            .px_2()
            .rounded(px(6.0))
            .cursor_pointer()
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .bg(mix(
                mix(palette.control, palette.control_hover, hovered),
                mix(palette.accent, palette.accent.opacity(0.85), hovered),
                on,
            ))
            .text_color(mix(
                mix(palette.muted, palette.text, hovered),
                palette.on_accent(),
                on,
            ))
            .active(|option| option.opacity(0.7))
            .child(label)
    }

    pub(super) fn options<E: IntoElement>(
        &self,
        options: impl IntoIterator<Item = E>,
    ) -> AnyElement {
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_1()
            .children(options)
            .into_any_element()
    }

    fn editor(
        &self,
        (module, path): (&'static str, &str),
        label: &str,
        description: Option<&str>,
        suffix: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let id = format!("{module}.{path}");
        let Some(editor) = self.editors.get(&(module, path.to_owned())) else {
            return self.row(&id, label, description, div());
        };
        match &editor.control {
            Control::Slider(state) => {
                let value = slider_label(state.read(cx).value(), suffix);
                // The thumb stays within the panel.
                let slider = div().w_full().px_1p5().child(Slider::new(state));
                self.stacked(&id, label, description, Some(value), slider)
            }
            Control::Text(state) => {
                let suffix = suffix.map(ToOwned::to_owned);
                let input = Input::new(state)
                    .small()
                    .when_some(suffix, |input, suffix| {
                        input.suffix(
                            div()
                                .text_size(px(11.5))
                                .text_color(palette.faint)
                                .child(suffix),
                        )
                    });
                self.stacked(&id, label, description, None, input)
            }
            Control::Color(state) => {
                let picker = h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_color(palette.muted)
                            .children(state.read(cx).value().map(hex)),
                    )
                    .child(ColorPicker::new(state).small().anchor(Anchor::TopRight));
                self.row(&id, label, description, picker)
            }
        }
    }

    fn list(
        &self,
        id: &str,
        module: &Arc<dyn DynModule>,
        path: &str,
        items: &[NodeValue],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = self.palette;
        let values: Vec<Value> = items
            .iter()
            .filter_map(|item| serde_json::to_value(configuration::Values(item)).ok())
            .collect();
        let chips = values.iter().enumerate().map(|(index, value)| {
            let mut changed = values.clone();
            changed.remove(index);
            let (module, path) = (module.clone(), path.to_owned());
            self.option(format!("{id}.{index}"), plain(value), false, window, cx)
                .gap_1()
                .child(
                    Icon::empty()
                        .path("icons/close.svg")
                        .size(px(12.0))
                        .text_color(palette.faint),
                )
                .on_click(cx.listener(move |gui, _, _, _| {
                    gui.actions.set(&module, &path, json!(changed));
                }))
        });
        let chips: Vec<_> = chips.collect();
        v_flex()
            .w_full()
            .gap_1p5()
            .when(!chips.is_empty(), |list| list.child(self.options(chips)))
            .children(
                self.adding
                    .get(&(module.name(), path.to_owned()))
                    .map(|state| self.add_field(state, module, path, values, cx)),
            )
    }

    /// Where a new item of a list is typed; Enter adds it.
    fn add_field(
        &self,
        state: &gpui::Entity<InputState>,
        module: &Arc<dyn DynModule>,
        path: &str,
        values: Vec<Value>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (module, path, input) = (module.clone(), path.to_owned(), state.clone());
        div()
            .w_full()
            .capture_key_down(cx.listener(move |gui, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "enter" {
                    return;
                }
                let typed = input.read(cx).value().trim().to_owned();
                if typed.is_empty() {
                    return;
                }
                let with = |item: Value| {
                    let items = values.iter().cloned().chain([item]);
                    Value::Array(items.collect())
                };
                // An empty list does not tell what it holds.
                let texts = with(typed.as_str().into());
                let numbers = typed.parse().ok().map(|number| with(Value::Number(number)));
                gui.actions.change(&module, &path, move |mut field| {
                    field.deserialize(texts).or_else(|error| match numbers {
                        Some(numbers) => field.deserialize(numbers),
                        None => Err(error),
                    })
                });
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }))
            .child(Input::new(state).small())
    }

    fn read_only(&self, value: &NodeValue) -> impl IntoElement {
        let value = serde_json::to_value(configuration::Values(value)).unwrap_or_default();
        div()
            .max_w(px(120.0))
            .truncate()
            .text_size(px(12.0))
            .text_color(self.palette.faint)
            .child(plain(&value))
    }
}

fn hex(color: gpui::Hsla) -> String {
    use gpui_component::Colorize;
    color.to_hex().to_uppercase()
}

/// A value without the quotes of JSON.
fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), ToOwned::to_owned)
}
