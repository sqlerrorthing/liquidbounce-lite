//! A module: its name and bind, and its settings when unfolded.

use std::f32::consts::PI;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
    radians,
};
use gpui_component::{Icon, h_flex, v_flex};
use module::{Bind, BindAction, keys};

use super::ClickGui;
use super::hint::hint;
use crate::model::ModuleState;
use crate::theme::mix;

/// The name of the fold with the settings of a module.
pub(super) fn fold(module: &str) -> String {
    format!("settings-{module}")
}

impl ClickGui {
    pub(super) fn module(
        &self,
        state: &ModuleState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let name = state.module.name();
        let fold = fold(name);
        let is_open = self.unfolded.contains(name);
        let shown = self.motion.fold(&fold, is_open, window);
        let settings = (shown > 0.0).then(|| {
            let settings = v_flex()
                .w_full()
                .px_2p5()
                .py_1()
                .when(!state.module.info().not_activatable, |settings| {
                    settings.child(self.bind(state, window, cx))
                })
                .children(self.settings(&state.module, "", &state.settings, window, cx));
            self.motion.wrap(&fold, shown, settings)
        });
        v_flex()
            .w_full()
            .flex_none()
            .rounded(px(8.0))
            .bg(mix(palette.card.opacity(0.0), palette.card, shown))
            .child(self.title(state, shown, window, cx))
            .children(settings)
            .into_any_element()
    }

    /// As in other click GUIs, the left button toggles, the right one unfolds and the
    /// middle one binds.
    fn title(
        &self,
        state: &ModuleState,
        shown: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = self.palette;
        let module = state.module.clone();
        let (name, info) = (module.name(), module.info());
        let is_on = state.enabled && !info.not_activatable;
        let on = self.motion.switch(&format!("on-{name}"), is_on, window);
        let id = format!("module-{name}");
        let hovered = self.motion.hover(&id, window);
        let off = palette.card_hover;
        let background = mix(
            mix(off.opacity(0.0), off, hovered),
            mix(palette.accent, palette.accent.opacity(0.86), hovered),
            on,
        );
        let color = mix(
            mix(palette.muted, palette.text, hovered),
            palette.on_accent(),
            on,
        );
        let hint = if self.capturing == Some(name) {
            Some(("Press a key".to_owned(), palette.accent))
        } else {
            let bind = state.bind;
            bind.is_bound()
                .then(|| (keys::name(bind.device, bind.key), palette.faint))
        };
        let title = h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .w_full()
            .h(px(32.0))
            .flex_none()
            .px_2p5()
            .gap_2()
            .rounded(px(8.0))
            .cursor_pointer()
            .text_size(px(13.0))
            .font_weight(FontWeight::MEDIUM)
            .bg(background)
            .text_color(color)
            .active(|title| title.opacity(0.8))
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    // Leans towards the mouse.
                    .pl(px(3.0) * hovered)
                    .child(name),
            )
            .when_some(hint, |title, (key, color)| {
                title.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0))
                        .text_color(mix(color, palette.on_accent().opacity(0.75), on))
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
            );
        match info.description {
            Some(description) => super::hint::hint(title, description, palette),
            None => title,
        }
    }

    /// The key, and right next to it what the key does.
    pub(super) fn bind(
        &self,
        state: &ModuleState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let waiting = self
            .motion
            .switch(&format!("waiting-{name}"), capturing, window);
        let part = |id: &str| {
            let id = format!("{id}-{name}");
            let hovered = self.motion.hover(&id, window);
            let hover = palette.control_hover;
            h_flex()
                .id(SharedString::from(id.clone()))
                .on_hover(Self::hovering(id, cx))
                .h_full()
                .px_2()
                .gap_1p5()
                .cursor_pointer()
                .bg(mix(hover.opacity(0.0), hover, hovered))
                .active(|part| part.opacity(0.7))
        };
        let action = part("bind-action")
            .rounded_r(px(5.0))
            .text_color(palette.accent)
            .font_weight(FontWeight::MEDIUM)
            .on_click(cx.listener(move |gui, _, _, _| {
                let (module, action) = (module.clone(), next);
                gui.actions
                    .push(move || module.set_bind(Bind { action, ..bind }));
            }))
            .child(action);
        let label = div().child(label);
        let label = if capturing {
            let breath = Animation::new(Duration::from_millis(1100)).repeat();
            label
                .with_animation("waiting", breath, |label, time| {
                    label.opacity((time * 2.0 * PI).cos().mul_add(0.25, 0.75))
                })
                .into_any_element()
        } else {
            label.into_any_element()
        };
        let control = h_flex()
            .h(px(24.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(mix(palette.border, palette.accent, waiting))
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
            .child(hint(action, does, palette));
        self.row(&format!("{name}.bind"), "Bind", None, control)
    }
}
