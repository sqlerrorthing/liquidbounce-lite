//! Buttons that show a key and wait for another one after a click.

use std::f32::consts::PI;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Context, Div, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{Icon, h_flex};
use module::{Bind, DynModule, Key};
use serde_json::json;

use super::ClickGui;
use crate::theme::mix;

/// What a key can go to.
#[derive(Clone)]
pub(super) enum KeyTarget {
    Bind(Arc<dyn DynModule>),
    /// The setting at a dotted path of a module.
    Setting(Arc<dyn DynModule>, String),
}

impl KeyTarget {
    fn id(&self) -> String {
        match self {
            Self::Bind(module) => format!("bind-{}", module.name()),
            Self::Setting(module, path) => format!("key-{}.{path}", module.name()),
        }
    }
}

impl ClickGui {
    /// Lets the next key go to `target`.
    pub(super) fn capture(&mut self, target: Option<KeyTarget>) {
        self.shared
            .capturing
            .store(target.is_some(), Ordering::Relaxed);
        self.capturing = target;
    }

    /// The key that something waited for is there; `None` leaves it without one.
    pub(super) fn captured(&mut self, key: Option<Key>) {
        match self.capturing.clone() {
            Some(KeyTarget::Bind(module)) => self.actions.push(move || {
                let bind = key.map_or(Bind::NONE, |key| Bind {
                    device: key.device,
                    key: key.code,
                    ..Bind::NONE
                });
                module.set_bind(bind.with_action(module.bind().action));
            }),
            Some(KeyTarget::Setting(module, path)) => {
                self.actions.set(&module, &path, json!(key));
            }
            None => {}
        }
        self.capture(None);
    }

    pub(super) fn is_capturing(&self, target: &KeyTarget) -> bool {
        let id = target.id();
        self.capturing.as_ref().is_some_and(|it| it.id() == id)
    }

    /// The control for a setting that is a key.
    pub(super) fn key_setting(
        &self,
        module: &Arc<dyn DynModule>,
        path: &str,
        key: Option<Key>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let target = KeyTarget::Setting(module.clone(), path.to_owned());
        self.key_frame(&target, window)
            .child(self.key_button(target, key, window, cx).rounded(px(5.0)))
    }

    /// What is around a [`key_button`](Self::key_button). It lights up while that waits.
    pub(super) fn key_frame(&self, target: &KeyTarget, window: &Window) -> Div {
        let palette = self.palette;
        let id = format!("waiting-{}", target.id());
        let waiting = self.motion.switch(&id, self.is_capturing(target), window);
        h_flex()
            .flex_none()
            .h(px(24.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(mix(palette.border, palette.accent, waiting))
            .bg(palette.control)
            .text_size(px(11.5))
    }

    pub(super) fn key_button(
        &self,
        target: KeyTarget,
        key: Option<Key>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.palette;
        let capturing = self.is_capturing(&target);
        let label = if capturing {
            let breath = Animation::new(Duration::from_millis(1100)).repeat();
            div()
                .child("Press a key")
                .with_animation("waiting", breath, |label, time| {
                    label.opacity((time * 2.0 * PI).cos().mul_add(0.25, 0.75))
                })
                .into_any_element()
        } else {
            let name = key.map_or_else(|| "None".to_owned(), String::from);
            div().child(name).into_any_element()
        };
        self.key_part(target.id(), window, cx)
            .text_color(if key.is_some() || capturing {
                palette.text
            } else {
                palette.muted
            })
            .on_click(cx.listener(move |gui, _, _, cx| {
                gui.capture((!capturing).then(|| target.clone()));
                cx.notify();
            }))
            .child(Icon::empty().path("icons/keyboard.svg").size(px(13.0)))
            .child(label)
    }

    /// Something to click in a [`key_frame`](Self::key_frame).
    pub(super) fn key_part(
        &self,
        id: String,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let hovered = self.motion.hover(&id, window);
        let hover = self.palette.control_hover;
        h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .h_full()
            .px_2()
            .gap_1p5()
            .cursor_pointer()
            .bg(mix(hover.opacity(0.0), hover, hovered))
            .active(|part| part.opacity(0.7))
    }
}
