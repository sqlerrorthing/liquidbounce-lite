use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::hud::{Component, HudContext, Tint, component};

/// A text of your own in the corner.
#[component(at(Left = 15, Top = 15), enabled)]
pub struct Watermark {
    #[config(default = "LiquidBounce".to_owned(), max_chars = 64)]
    pub text: String,
    #[config(flatten)]
    pub tint: Tint,
}

impl Component for Watermark {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let text = match self.text.trim() {
            // So that it can still be grabbed.
            "" if cx.is_editing => "Watermark",
            "" => return None,
            text => text,
        };
        let content = div()
            .whitespace_nowrap()
            .text_size(px(30.0))
            .line_height(px(36.0))
            .font_weight(FontWeight::BOLD)
            .text_color(self.tint.color(cx.palette))
            .child(text.to_owned());
        Some(content)
    }
}
