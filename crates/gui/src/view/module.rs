//! A module: its name and bind, and its settings when unfolded.

use std::f32::consts::PI;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, radians,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, h_flex, v_flex};
use module::{Bind, BindAction, keys};

use super::ClickGui;
use crate::model::ModuleState;

impl ClickGui {
    pub(super) fn module(
        &self,
        state: &ModuleState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let name = state.module.name();
        let fold = self.folds.get(name);
        let shown = fold.map_or(0.0, |fold| fold.shown());
        let settings = fold.filter(|_| shown > 0.0).map(|fold| {
            let settings = v_flex()
                .w_full()
                .px_2p5()
                .pb_2()
                .children(state.module.info().description.map(|description| {
                    div()
                        .pt_2()
                        .pb_1()
                        .text_size(px(11.0))
                        .text_color(palette.muted)
                        .child(description)
                }))
                .when(!state.module.info().not_activatable, |settings| {
                    settings.child(self.bind(state, cx))
                })
                .children(self.settings(&state.module, "", &state.settings, cx));
            fold.wrap(settings, window)
        });
        v_flex()
            .w_full()
            .flex_none()
            .rounded(px(8.0))
            .when(shown > 0.0, |module| module.bg(palette.card))
            .child(self.title(state, shown, cx))
            .children(settings)
            .into_any_element()
    }

    /// As in other click GUIs, the left button toggles, the right one unfolds and the
    /// middle one binds.
    fn title(&self, state: &ModuleState, shown: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let module = state.module.clone();
        let (name, info) = (module.name(), module.info());
        let is_on = state.enabled && !info.not_activatable;
        let hint = if self.capturing == Some(name) {
            Some(("Press a key".to_owned(), palette.accent))
        } else {
            let bind = state.bind;
            bind.is_bound()
                .then(|| (keys::name(bind.device, bind.key), palette.faint))
        };
        h_flex()
            .id(SharedString::from(format!("module-{name}")))
            .w_full()
            .h(px(32.0))
            .flex_none()
            .px_2p5()
            .gap_2()
            .rounded(px(8.0))
            .cursor_pointer()
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .map(|title| {
                if is_on {
                    title
                        .bg(palette.accent)
                        .text_color(palette.on_accent())
                        .hover(|title| title.bg(palette.accent.opacity(0.88)))
                } else {
                    title
                        .text_color(palette.muted)
                        .hover(|title| title.bg(palette.card_hover).text_color(palette.text))
                }
            })
            .on_click(cx.listener(move |gui, _, _, _| gui.toggle(&module)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |gui, _, window, cx| gui.expand(name, window, cx)),
            )
            .when(!info.not_activatable, |title| {
                title.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |gui, _, _, cx| {
                        gui.capture(Some(name));
                        cx.notify();
                    }),
                )
            })
            // An unfolded module shows it below, where the tooltip would be in the way.
            .when_some(
                info.description.filter(|_| shown <= 0.0),
                |title, description| {
                    title.tooltip(move |window, cx| Tooltip::new(description).build(window, cx))
                },
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
            .when_some(hint, |title, (key, color)| {
                title.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0))
                        .text_color(if is_on {
                            palette.on_accent().opacity(0.75)
                        } else {
                            color
                        })
                        .child(key),
                )
            })
            .child(
                div()
                    .id(SharedString::from(format!("expand-{name}")))
                    .flex_none()
                    .rounded(px(5.0))
                    .p(px(3.0))
                    .hover(|button| button.bg(palette.control_hover))
                    .on_click(cx.listener(move |gui, _, window, cx| {
                        cx.stop_propagation();
                        gui.expand(name, window, cx);
                    }))
                    .child(
                        Icon::empty()
                            .path("icons/chevron-down.svg")
                            .size(px(14.0))
                            .rotate(radians(PI * shown)),
                    ),
            )
    }

    /// The key, and right next to it what the key does.
    fn bind(&self, state: &ModuleState, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette;
        let module = state.module.clone();
        let name = module.name();
        let bind = state.bind;
        let capturing = self.capturing == Some(name);
        let label = if capturing {
            "Press a key".into()
        } else if bind.is_bound() {
            keys::name(bind.device, bind.key)
        } else {
            "None".into()
        };
        let (action, next, does) = match bind.action {
            BindAction::Toggle => ("Toggle", BindAction::Hold, "The key toggles the module"),
            BindAction::Hold => ("Hold", BindAction::Smart, "Enabled while the key is held"),
            BindAction::Smart => (
                "Smart",
                BindAction::Toggle,
                "A tap toggles, holding enables until the key is released",
            ),
        };
        let part = |id: &str| {
            h_flex()
                .id(SharedString::from(format!("{id}-{name}")))
                .h_full()
                .px_2()
                .gap_1p5()
                .cursor_pointer()
                .hover(|part| part.bg(palette.control_hover))
        };
        let control = h_flex()
            .h(px(24.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(if capturing {
                palette.accent
            } else {
                palette.border
            })
            .bg(palette.control)
            .text_size(px(11.5))
            .child(
                part("bind")
                    .rounded_l(px(5.0))
                    .text_color(if bind.is_bound() || capturing {
                        palette.text
                    } else {
                        palette.muted
                    })
                    .on_click(cx.listener(move |gui, _, _, cx| {
                        gui.capture((!capturing).then_some(name));
                        cx.notify();
                    }))
                    .child(Icon::empty().path("icons/keyboard.svg").size(px(13.0)))
                    .child(label),
            )
            .child(div().w(px(1.0)).h_full().bg(palette.border))
            .child(
                part("bind-action")
                    .rounded_r(px(5.0))
                    .text_color(palette.accent)
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(move |gui, _, _, _| {
                        let (module, action) = (module.clone(), next);
                        gui.actions
                            .push(move || module.set_bind(Bind { action, ..bind }));
                    }))
                    .tooltip(move |window, cx| Tooltip::new(does).build(window, cx))
                    .child(action),
            );
        self.row(&format!("{name}.bind"), "Bind", None, control)
    }
}
