use client::hud::Key;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, px};
use gpui_component::{h_flex, v_flex};

use crate::hud::{BACKGROUND, Component, HudContext, card, component};
use crate::theme::mix;

/// The movement keys you press.
#[component(at(Left = 15, Bottom = 15))]
pub struct Keystrokes {}

impl Component for Keystrokes {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        const KEY: f32 = 50.0;
        const GAP: f32 = 5.0;
        let palette = cx.palette;
        let [forward, left, back, right, jump] = &cx.state.data.keys;
        let key = |id: &str, key: &Key, width: f32| {
            let down = cx
                .motion
                .switch(&format!("key-{id}"), key.is_down, cx.window);
            card()
                .w(px(width))
                .h(px(KEY))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .bg(mix(BACKGROUND, palette.accent.opacity(0.9), down))
                .text_color(mix(palette.text, palette.on_accent(), down))
                .font_weight(FontWeight::SEMIBOLD)
                .child(key.label.clone())
        };
        let wide = KEY * 3.0 + GAP * 2.0;
        let content = v_flex()
            .gap(px(GAP))
            .items_center()
            .child(key("forward", forward, KEY))
            .child(
                h_flex()
                    .gap(px(GAP))
                    .child(key("left", left, KEY))
                    .child(key("back", back, KEY))
                    .child(key("right", right, KEY)),
            )
            .child(key("jump", jump, wide));
        Some(content)
    }
}
