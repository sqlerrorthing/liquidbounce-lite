use client::hud::Picture;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{h_flex, v_flex};

use crate::hud::{Component, HudContext, card, component};

/// The effects you have.
#[component(at(Right = 15, Bottom = 15), enabled)]
pub struct Effects {}

impl Component for Effects {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let palette = cx.palette;
        let effects = &cx.state.data.effects;
        if effects.is_empty() {
            return None;
        }
        let rows = effects.iter().map(|effect| {
            let level = (effect.level > 1).then(|| {
                div()
                    .text_color(palette.accent)
                    .child(effect.level.to_string())
            });
            let time = effect.seconds.map_or_else(
                || "∞".to_owned(),
                |seconds| match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
                    (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
                    (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
                },
            );
            h_flex()
                .gap_2()
                .font_weight(FontWeight::MEDIUM)
                .child(cx.picture(Picture::Effect(effect.id.clone()), 18.0))
                .child(effect.name.clone())
                .children(level)
                .child(div().flex_1())
                .child(
                    div()
                        .pl_2()
                        .text_size(px(12.0))
                        .text_color(palette.muted)
                        .child(time),
                )
        });
        let content = card()
            .px_2p5()
            .py_1p5()
            .whitespace_nowrap()
            .child(v_flex().gap(px(5.0)).children(rows));
        Some(content)
    }
}
