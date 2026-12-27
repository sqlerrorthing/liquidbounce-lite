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
    type Data = ();

    fn read(&self) -> Option<()> {
        (!self.text.trim().is_empty()).then_some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        div()
            .whitespace_nowrap()
            .text_size(px(30.0))
            .line_height(px(36.0))
            .font_weight(FontWeight::BOLD)
            .text_color(self.tint.color(cx.palette))
            .child(self.text.trim().to_owned())
    }
}
