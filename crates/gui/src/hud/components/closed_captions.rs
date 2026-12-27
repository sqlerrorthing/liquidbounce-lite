use client::hud::CaptionDirection;
use gpui::prelude::FluentBuilder;
use gpui::{IntoElement, ParentElement, Styled, div, px};
use gpui_component::{Icon, h_flex, v_flex};

use crate::hud::{Component, HudContext, card, component, rich};

/// The game's subtitles for sounds. They have to be on in its accessibility settings.
#[component(at(Right = 2, Bottom = 40))]
pub struct ClosedCaptions {}

impl Component for ClosedCaptions {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let palette = cx.palette;
        let captions = &cx.state.data.captions;
        if captions.is_empty() {
            return None;
        }
        let rows = captions.iter().map(|caption| {
            let arrow = |direction: CaptionDirection| {
                let icon = match direction {
                    CaptionDirection::Left => "icons/chevron-left.svg",
                    CaptionDirection::Right => "icons/chevron-right.svg",
                };
                let is_shown = caption.direction == Some(direction);
                div().size(px(14.0)).flex_none().when(is_shown, |arrow| {
                    arrow.child(
                        Icon::empty()
                            .path(icon)
                            .size(px(14.0))
                            .text_color(palette.accent),
                    )
                })
            };
            h_flex()
                .gap_2()
                .justify_between()
                .opacity(f32::from(caption.brightness) / 255.0)
                .child(arrow(CaptionDirection::Left))
                .child(rich(&caption.text))
                .child(arrow(CaptionDirection::Right))
        });
        let content = card()
            .px_2()
            .py_1p5()
            .child(v_flex().gap(px(2.0)).children(rows));
        Some(content)
    }
}
