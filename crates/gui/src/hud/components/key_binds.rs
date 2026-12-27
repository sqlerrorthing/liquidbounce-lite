use gpui::{Empty, FontWeight, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{h_flex, v_flex};
use module::keys;

use crate::hud::{Component, HudContext, card, component};
use crate::theme::mix;

/// The modules with a key.
#[component(at(Left = 15, Top = 90), enabled)]
pub struct KeyBinds {}

impl Component for KeyBinds {
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        let palette = cx.palette;
        let bound = cx.modules.iter().filter(|module| module.bind.is_bound());
        let bound: Vec<_> = bound.collect();
        if bound.is_empty() {
            return match cx.is_editing {
                true => cx.placeholder("KeyBinds"),
                false => Empty.into_any_element(),
            };
        }
        let rows = bound.iter().map(|module| {
            let id = format!("bind-{}", module.name);
            let on = cx.motion.switch(&id, module.enabled, cx.window);
            h_flex()
                .justify_between()
                .gap_5()
                .child(
                    div()
                        .text_color(mix(palette.muted, palette.text, on))
                        .font_weight(FontWeight::MEDIUM)
                        .child(module.name),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .bg(mix(palette.control, palette.accent.opacity(0.25), on))
                        .text_color(mix(palette.muted, palette.accent, on))
                        .text_size(px(11.0))
                        .line_height(px(17.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(keys::name(module.bind.device, module.bind.key)),
                )
        });
        card()
            .min_w(px(170.0))
            .child(cx.heading("icons/keyboard.svg", "Key binds"))
            .child(
                v_flex()
                    .px_3()
                    .pt_1p5()
                    .pb_2()
                    .gap_1()
                    .text_size(px(13.0))
                    .whitespace_nowrap()
                    .children(rows),
            )
            .into_any_element()
    }
}
