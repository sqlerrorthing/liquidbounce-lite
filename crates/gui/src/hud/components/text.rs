use client::DVec3;
use client::world::{Game, Level, LocalPlayer};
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
    /// The text with its values.
    type Data = String;

    fn read(&self) -> Option<String> {
        let text = fill(&self.text, value);
        (!text.trim().is_empty()).then_some(text)
    }

    #[allow(clippy::cast_precision_loss)]
    fn render(&self, text: &String, _: &mut HudContext<'_>) -> impl IntoElement {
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
        div()
            .relative()
            .children(shadow)
            .child(line().relative().text_color(color(self.color)))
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

/// The value called `name`, like `health` or `position.x`, as it is in the game now.
fn value(name: &str) -> Option<String> {
    let player = LocalPlayer::get()?;
    let vector = |vector: DVec3, axis: &str| {
        Some(number(match axis {
            "x" => vector.x,
            "y" => vector.y,
            "z" => vector.z,
            _ => return None,
        }))
    };
    if let Some((name, axis)) = name.split_once('.') {
        return match name {
            "position" => vector(player.position(), axis),
            "block_position" => vector(player.position().floor(), axis),
            "velocity" => vector(player.velocity(), axis),
            _ => None,
        };
    }
    let float = |value: f32| number(value.into());
    Some(match name {
        "name" | "username" => player.name(),
        "dimension" => Level::get()?.dimension(),
        "game_mode" => player.game_mode(),
        "yaw" => float(player.yaw()),
        "pitch" => float(player.pitch()),
        // Blocks per second, without falling.
        "speed" => {
            let velocity = player.velocity();
            number(velocity.x.hypot(velocity.z) * 20.0)
        }
        "health" => float(player.health()),
        "max_health" => float(player.max_health()),
        "absorption" => float(player.absorption()),
        "armor" => player.armor().to_string(),
        "food" => player.food().to_string(),
        "air" => player.air().to_string(),
        "level" => player.experience_level().to_string(),
        "ping" => player.ping().to_string(),
        "fps" => Game::fps().to_string(),
        _ => return None,
    })
}

/// Puts values in place of their names in braces: `{fps} FPS`.
fn fill(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        filled.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('}');
        match end.and_then(|end| Some((end, value(&rest[1..end])?))) {
            Some((end, value)) => {
                filled.push_str(&value);
                rest = &rest[end + 1..];
            }
            None => {
                filled.push('{');
                rest = &rest[1..];
            }
        }
    }
    filled + rest
}

fn number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_put_into_a_text() {
        let value = |name: &str| (name == "fps").then(|| "144".to_owned());
        for (text, expected) in [
            ("{fps} FPS", "144 FPS"),
            ("{what} {fps", "{what} {fps"),
            ("{{fps}}", "{144}"),
        ] {
            assert_eq!(fill(text, value), expected);
        }
    }
}
