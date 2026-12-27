use configuration::{Color, Config, Toggleable};
use gpui::prelude::FluentBuilder;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px, relative};

use crate::hud::{Component, HudContext, color, component};

/// A text of your own. Values go in braces, like {fps}, {ping} or {position.x}.
#[component(at(CenterTranslated = 0, CenterTranslated = 0), many)]
pub struct Text {
    /// Values go in braces: {fps}, {ping}, {speed}, {name}, {health}, {food}, {armor},
    /// {level}, {yaw}, {pitch}, {dimension}, {position.x}, {block_position.x}, ...
    #[config(default = "Text".to_owned())]
    pub text: String,
    #[config(default = Color::rgb(255, 255, 255))]
    pub color: Color,
    #[config(range = 1..=100, default = 14, suffix = "px")]
    pub size: u32,
    pub bold: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub shadow: Toggleable<Shadow>,
}

impl Component for Text {
    #[allow(clippy::cast_precision_loss)]
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let player = cx.state.data.player.as_ref();
        let text = player.map_or_else(|| self.text.clone(), |it| it.fill(&self.text));
        // So that it can still be grabbed.
        let text = if text.trim().is_empty() && cx.is_editing {
            "Text".to_owned()
        } else {
            text
        };
        let line = || {
            let mut line = div()
                .whitespace_nowrap()
                .text_size(px(self.size as f32))
                .line_height(relative(1.25))
                .when(self.bold, |line| line.font_weight(FontWeight::BOLD))
                .when(self.underline, gpui::Styled::underline);
            if self.strikethrough {
                line = line.line_through();
            }
            line.child(text.clone())
        };
        let shadow = self.shadow.enabled.then(|| {
            line()
                .absolute()
                .left(px(self.shadow.offset_x as f32))
                .top(px(self.shadow.offset_y as f32))
                .text_color(color(self.shadow.color))
        });
        let content = div()
            .relative()
            .children(shadow)
            .child(line().relative().text_color(color(self.color)));
        Some(content)
    }
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Shadow {
    #[config(range = -10..=10, default = 1, suffix = "px")]
    pub offset_x: i32,
    #[config(range = -10..=10, default = 1, suffix = "px")]
    pub offset_y: i32,
    #[config(default = Color::rgb(0, 0, 0))]
    pub color: Color,
}
