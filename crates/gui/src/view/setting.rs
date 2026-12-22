//! A module's settings, a row for each.

use std::sync::Arc;

use configuration::{Node, NodeValue};
use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::color_picker::ColorPicker;
use gpui_component::input::{Input, InputState};
use gpui_component::slider::Slider;
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::DynModule;
use serde_json::{Value, json};

use super::editor::{Control, slider_label};
use super::{ClickGui, join};
use crate::model::title;

impl ClickGui {
    pub(super) fn settings(
        &self,
        module: &Arc<dyn DynModule>,
        prefix: &str,
        nodes: &[Node],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        nodes
            .iter()
            .filter(|node| node.visible)
            .map(|node| self.setting(module, &join(prefix, &node.name), node, cx))
            .collect()
    }

    fn setting(
        &self,
        module: &Arc<dyn DynModule>,
        path: &str,
        node: &Node,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = module.name();
        let id = SharedString::from(format!("{name}.{path}"));
        let label = title(&node.name);
        let description = node.description.as_deref();
        match &node.value {
            NodeValue::Bool { value } => {
                let switch = self.switch(id, *value, module, path.to_owned(), cx);
                self.row(&label, description, switch)
            }
            NodeValue::Toggle { enabled, fields } => {
                let switch = self.switch(id, *enabled, module, join(path, "enabled"), cx);
                let nested = if *enabled {
                    self.settings(module, path, fields, cx)
                } else {
                    Vec::new()
                };
                self.nested(self.row(&label, description, switch), nested)
            }
            NodeValue::Group { fields } => {
                let nested = self.settings(module, path, fields, cx);
                self.nested(self.row(&label, description, div()), nested)
            }
            NodeValue::Choice { value, choices } | NodeValue::Mode { value, choices, .. } => {
                let options = choices.iter().map(|choice| {
                    let (module, path, choice) = (module.clone(), path.to_owned(), choice.clone());
                    self.option(format!("{id}.{choice}"), title(&choice), *value == choice)
                        .on_click(cx.listener(move |gui, _, _, _| {
                            gui.actions.select(&module, &path, choice.clone());
                        }))
                });
                let options = self.options(options);
                let nested = self.settings(module, path, node.value.fields(), cx);
                self.nested(self.row(&label, description, options), nested)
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
                    self.option(format!("{id}.{choice}"), title(choice), selected)
                        .on_click(cx.listener(move |gui, _, _, _| {
                            gui.actions.set(&module, &path, json!(changed));
                        }))
                });
                self.row(&label, description, self.options(options))
            }
            NodeValue::List { items } => {
                let list = self.list(id, module, path, items, cx);
                self.row(&label, description, list)
            }
            NodeValue::Int { suffix, .. }
            | NodeValue::Float { suffix, .. }
            | NodeValue::IntRange { suffix, .. }
            | NodeValue::FloatRange { suffix, .. } => {
                let control = self.editor(name, path, suffix.as_deref(), cx);
                self.row(&label, description, control)
            }
            NodeValue::Text { .. } | NodeValue::Color { .. } => {
                let control = self.editor(name, path, None, cx);
                self.row(&label, description, control)
            }
            other => self.row(&label, description, self.read_only(other)),
        }
    }

    /// A name on the left and a control on the right.
    pub(super) fn row(
        &self,
        label: &str,
        description: Option<&str>,
        control: impl IntoElement,
    ) -> AnyElement {
        let palette = self.palette;
        h_flex()
            .w_full()
            .min_h(px(42.0))
            .py_1p5()
            .gap_6()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(160.0))
                    .child(div().text_size(px(13.0)).child(label.to_owned()))
                    .children(description.map(|description| {
                        div()
                            .text_size(px(11.5))
                            .text_color(palette.faint)
                            .child(description.to_owned())
                    })),
            )
            .child(control)
            .into_any_element()
    }

    /// A row, and below it the settings that belong to it.
    fn nested(&self, row: AnyElement, settings: Vec<AnyElement>) -> AnyElement {
        if settings.is_empty() {
            return row;
        }
        v_flex()
            .w_full()
            .child(row)
            .child(
                v_flex()
                    .ml_1()
                    .pl_4()
                    .border_l_2()
                    .border_color(self.palette.border)
                    .children(settings),
            )
            .into_any_element()
    }

    fn switch(
        &self,
        id: SharedString,
        checked: bool,
        module: &Arc<dyn DynModule>,
        path: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let module = module.clone();
        Switch::new(id)
            .small()
            .checked(checked)
            .on_change(cx.listener(move |gui, checked: &bool, _, _| {
                gui.actions.set(&module, &path, json!(*checked));
            }))
    }

    /// Something to pick, among [`options`](Self::options).
    pub(super) fn option(&self, id: String, label: String, selected: bool) -> Stateful<Div> {
        let palette = self.palette;
        h_flex()
            .id(SharedString::from(id))
            .h(px(26.0))
            .px_2p5()
            .rounded(px(7.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .map(|option| {
                if selected {
                    option
                        .bg(palette.accent)
                        .text_color(palette.on_accent())
                        .hover(|option| option.bg(palette.accent.opacity(0.85)))
                } else {
                    option
                        .bg(palette.control)
                        .text_color(palette.muted)
                        .hover(|option| option.bg(palette.control_hover).text_color(palette.text))
                }
            })
            .child(label)
    }

    pub(super) fn options<E: IntoElement>(
        &self,
        options: impl IntoIterator<Item = E>,
    ) -> AnyElement {
        h_flex()
            .max_w(px(400.0))
            .flex_wrap()
            .justify_end()
            .gap_1p5()
            .children(options)
            .into_any_element()
    }

    fn editor(
        &self,
        module: &'static str,
        path: &str,
        suffix: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let Some(editor) = self.editors.get(&(module, path.to_owned())) else {
            return div().into_any_element();
        };
        match &editor.control {
            Control::Slider(state) => h_flex()
                .gap_3()
                .child(div().w(px(220.0)).child(Slider::new(state)))
                .child(
                    div()
                        .w(px(84.0))
                        .text_right()
                        .text_size(px(12.0))
                        .text_color(palette.muted)
                        .child(slider_label(state.read(cx).value(), suffix)),
                )
                .into_any_element(),
            Control::Text(state) => div()
                .w(px(220.0))
                .child(Input::new(state).small().when_some(
                    suffix.map(ToOwned::to_owned),
                    |input, suffix| {
                        input.suffix(
                            div()
                                .text_size(px(12.0))
                                .text_color(palette.faint)
                                .child(suffix),
                        )
                    },
                ))
                .into_any_element(),
            Control::Color(state) => h_flex()
                .gap_2p5()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(palette.muted)
                        .children(state.read(cx).value().map(hex)),
                )
                .child(ColorPicker::new(state).small().anchor(Anchor::TopRight))
                .into_any_element(),
        }
    }

    fn list(
        &self,
        id: SharedString,
        module: &Arc<dyn DynModule>,
        path: &str,
        items: &[NodeValue],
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
            self.option(format!("{id}.{index}"), plain(value), false)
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
            .items_end()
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
            .w(px(220.0))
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
            .max_w(px(400.0))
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
