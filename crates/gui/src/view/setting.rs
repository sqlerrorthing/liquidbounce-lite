//! A module's settings, a row for each.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use configuration::{Node, NodeValue};
use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
    radians,
};
use gpui_component::color_picker::ColorPicker;
use gpui_component::input::{Input, InputState};
use gpui_component::slider::Slider;
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::DynModule;
use serde_json::{Value, json};

use super::editor::Control;
use super::hint::hint;
use super::{ClickGui, join};
use crate::model::title;
use crate::theme::mix;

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
                // They can be looked at while it is off, too.
                let has_fields = fields.iter().any(|field| field.visible);
                let (row, open) =
                    self.fold_row(&id, &label, description, has_fields, switch, window, cx);
                self.fold(&id, row, open, window, || {
                    self.nested(self.settings(module, path, fields, window, cx))
                })
            }
            NodeValue::Group { fields } => {
                let (row, open) = self.fold_row(&id, &label, description, true, div(), window, cx);
                self.fold(&id, row, open, window, || {
                    self.nested(self.settings(module, path, fields, window, cx))
                })
            }
            NodeValue::Choice { value, choices } => {
                let menu = self.dropdown(&id, module, path, value, choices, window, cx);
                self.stacked(&id, &label, description, None, menu)
            }
            NodeValue::Mode { value, choices, .. } => {
                let fields = node.value.fields();
                let has_fields = fields.iter().any(|field| field.visible);
                let (row, open) =
                    self.fold_row(&id, &label, description, has_fields, div(), window, cx);
                let menu = self.dropdown(&id, module, path, value, choices, window, cx);
                let choice = v_flex().w_full().pb_1p5().child(row).child(menu);
                // It stays while the settings of the last choice go away.
                let open = open || !has_fields;
                self.fold(&id, choice.into_any_element(), open, window, || {
                    let nested = self.nested(self.settings(module, path, fields, window, cx));
                    self.motion
                        .swap(&format!("mode-{id}"), value, nested, window)
                })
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
                let options = self.options(options);
                let (row, open) = self.fold_row(&id, &label, description, true, div(), window, cx);
                self.fold(&id, row, open, window, || div().pb_1p5().child(options))
            }
            NodeValue::List { items } => {
                let list = self.list(&id, module, path, items, window, cx);
                self.stacked(&id, &label, description, None, list)
            }
            NodeValue::Int { suffix, .. }
            | NodeValue::Float { suffix, .. }
            | NodeValue::IntRange { suffix, .. }
            | NodeValue::FloatRange { suffix, .. } => self.editor(
                (module, path),
                &label,
                description,
                suffix.as_deref(),
                window,
                cx,
            ),
            NodeValue::Key { value } => {
                let button = self.key_setting(module, path, *value, window, cx);
                self.row(&id, &label, description, button)
            }
            NodeValue::Text { .. } | NodeValue::Color { .. } | NodeValue::Curve { .. } => {
                self.editor((module, path), &label, description, None, window, cx)
            }
            other => self.row(&id, &label, description, self.read_only(other)),
        }
    }

    /// The row of something with settings or options of its own, which are folded up at first.
    /// While `has_settings`, a click on its name folds them. Returns whether they show, too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fold_row(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        has_settings: bool,
        control: impl IntoElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let palette = self.palette;
        let is_open = self.opened.contains(id);
        let name = format!("name-{id}");
        let hovered = self.motion.hover(&name, window);
        let foldable = self
            .motion
            .switch(&format!("foldable-{id}"), has_settings, window);
        let open = self.motion.fold(&format!("open-{id}"), is_open, window);
        let fold = id.to_owned();
        let name = h_flex()
            .id(SharedString::from(name.clone()))
            .on_hover(Self::hovering(name, cx))
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(div().min_w_0().truncate().child(label.to_owned()))
            .child(
                Icon::empty()
                    .path("icons/chevron-down.svg")
                    .size(px(13.0))
                    .flex_none()
                    .text_color(mix(palette.faint, palette.text, hovered).opacity(foldable))
                    // To the right when folded up.
                    .rotate(radians(FRAC_PI_2 * (open - 1.0))),
            )
            .when(has_settings, |name| {
                name.cursor_pointer()
                    .on_click(cx.listener(move |gui, _, _, cx| {
                        if !gui.opened.remove(&fold) {
                            gui.opened.insert(fold.clone());
                        }
                        cx.notify();
                    }))
            });
        let row = self.row_of(id, name, description, control);
        (row, has_settings && is_open)
    }

    /// `row`, and below it the settings that belong to it while they show.
    pub(super) fn fold<E: IntoElement>(
        &self,
        id: &str,
        row: AnyElement,
        is_open: bool,
        window: &Window,
        settings: impl FnOnce() -> E,
    ) -> AnyElement {
        let fold = format!("nested-{id}");
        let shown = self.motion.fold(&fold, is_open, window);
        if shown <= 0.0 {
            return row;
        }
        let settings = self.motion.wrap(&fold, shown, settings());
        v_flex()
            .w_full()
            .child(row)
            .child(settings)
            .into_any_element()
    }

    /// A name on the left and a control on the right.
    pub(super) fn row(
        &self,
        id: &str,
        label: &str,
        description: Option<&str>,
        control: impl IntoElement,
    ) -> AnyElement {
        let name = div().flex_1().min_w_0().truncate().child(label.to_owned());
        self.row_of(id, name, description, control)
    }

    fn row_of(
        &self,
        id: &str,
        name: impl IntoElement,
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
            .child(name)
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
        value: Option<AnyElement>,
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

    #[allow(clippy::too_many_arguments)]
    fn editor(
        &self,
        (module, path): (&Arc<dyn DynModule>, &str),
        label: &str,
        description: Option<&str>,
        suffix: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let id = format!("{}.{path}", module.name());
        let Some(editor) = self.editors.get(&(module.name(), path.to_owned())) else {
            return self.row(&id, label, description, div());
        };
        match &editor.control {
            Control::Slider(state, scale) => {
                let value = state.read(cx).value();
                let value = self.slider_number((module, path), value, suffix, *scale, window, cx);
                // The thumb stays within the panel.
                let slider = div().w_full().px_2().pt_1().child(Slider::new(state));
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
            Control::Curve(state, focus) => {
                let reset = self.reset((module, path), editor.reset(), window, cx);
                self.curve(&id, label, description, reset, (state, focus), window, cx)
            }
        }
    }

    /// The icon that resets a setting to `value`. There is none if nothing would change.
    fn reset(
        &self,
        (module, path): (&Arc<dyn DynModule>, &str),
        value: Option<Value>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = format!("reset-{}.{path}", module.name());
        let icon = "icons/rotate-ccw.svg";
        self.icon_button(id, icon, "Reset", value.is_some(), window, cx)
            .when_some(value, |icon, value| {
                let (module, path) = (module.clone(), path.to_owned());
                icon.on_click(cx.listener(move |gui, _, _, _| {
                    gui.actions.set(&module, &path, value.clone());
                }))
            })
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
