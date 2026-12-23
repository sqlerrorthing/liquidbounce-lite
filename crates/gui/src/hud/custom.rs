//! Texts and pictures of the user, and the game's captions.

use client::hud::{CaptionDirection, Image, Text};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ParentElement, Styled,
    div, img, px, relative,
};
use gpui_component::{Icon, h_flex, v_flex};

use super::{Drawing, card, color, rich};

impl Drawing<'_> {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn text(&self, settings: &Text) -> AnyElement {
        let player = self.state.data.player.as_ref();
        let text = player.map_or_else(|| settings.text.clone(), |it| it.fill(&settings.text));
        // So that it can still be grabbed.
        let text = if text.trim().is_empty() && self.is_editing {
            "Text".to_owned()
        } else {
            text
        };
        let line = || {
            let mut line = div()
                .whitespace_nowrap()
                .text_size(px(settings.size as f32))
                .line_height(relative(1.25))
                .when(settings.bold, |line| line.font_weight(FontWeight::BOLD))
                .when(settings.underline, gpui::Styled::underline);
            if settings.strikethrough {
                line = line.line_through();
            }
            line.child(text.clone())
        };
        let shadow = settings.shadow.enabled.then(|| {
            line()
                .absolute()
                .left(px(settings.shadow.offset_x as f32))
                .top(px(settings.shadow.offset_y as f32))
                .text_color(color(settings.shadow.color))
        });
        div()
            .relative()
            .children(shadow)
            .child(line().relative().text_color(color(settings.color)))
            .into_any_element()
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn image(&self, settings: &Image) -> Option<AnyElement> {
        let loaded = settings.path().and_then(|path| self.images.get(&path));
        let Some(Ok(image)) = loaded else {
            // So that it can still be grabbed.
            let text = match loaded {
                Some(_) => "Cannot be shown",
                None => "No file",
            };
            return self.is_editing.then(|| {
                card()
                    .size(px(96.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(self.palette.muted)
                    .child(text)
                    .into_any_element()
            });
        };
        let size = image.size(0).map(|side| px(side.0 as f32 * settings.scale));
        let image = img(ImageSource::Render(image.clone()))
            // Animated ones need it.
            .id("image")
            .size_full();
        let image = div()
            .w(size.width)
            .h(size.height)
            .opacity(settings.opacity as f32 / 100.0)
            .child(image);
        Some(image.into_any_element())
    }

    pub(super) fn closed_captions(&self) -> Option<AnyElement> {
        let palette = self.palette;
        let captions = &self.state.data.captions;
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
        Some(content.into_any_element())
    }
}
