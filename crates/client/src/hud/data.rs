use std::collections::BTreeMap;

use super::RichText;
use crate::{DVec3, Rotation};

/// The local player, and with it all that a text can have in braces.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudPlayer {
    pub name: String,
    /// The identifier of the dimension, like `minecraft:overworld`.
    pub dimension: String,
    pub position: DVec3,
    pub velocity: DVec3,
    pub rotation: Rotation,
    /// `survival`, `creative`, ...
    pub game_mode: String,
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub armor: u32,
    pub food: u32,
    pub air: u32,
    pub max_air: u32,
    pub experience_level: u32,
    /// Towards the next level, from 0 to 1.
    pub experience_progress: f32,
    pub selected_slot: u8,
    pub off_hand: bool,
    /// In milliseconds.
    pub ping: u32,
    pub fps: u32,
}

/// An entity the player fights.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudTarget {
    pub name: String,
    pub is_player: bool,
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub armor: u32,
    /// How much is left of the armor's durability from the head to the feet, from 0 to 1.
    /// `None` where there is none.
    pub durability: [Option<f32>; 4],
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Effect {
    /// Like `minecraft:speed`.
    pub id: String,
    pub name: String,
    /// 1 for the weakest.
    pub level: u32,
    /// `None` if it does not end.
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scoreboard {
    pub title: RichText,
    /// Names with their scores.
    pub rows: Vec<(RichText, RichText)>,
}

/// A key that moves the player.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Key {
    pub label: String,
    pub is_down: bool,
}

/// What the game writes above the hotbar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayMessage {
    pub text: RichText,
}

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionDirection {
    Left,
    Right,
}

/// The subtitle of a sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caption {
    pub text: RichText,
    pub direction: Option<CaptionDirection>,
    /// How recent it is, from 0 to 255.
    pub brightness: u8,
}

/// The game, as far as the HUD needs it. What no element shows is left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudData {
    /// `None` outside of a world.
    pub player: Option<HudPlayer>,
    pub target: Option<HudTarget>,
    pub effects: Vec<Effect>,
    pub scoreboard: Option<Scoreboard>,
    /// Forwards, left, backwards, right and jump.
    pub keys: [Key; 5],
    /// The items of the inventory by their identifier.
    pub items: BTreeMap<String, u32>,
    /// The name of the item in the hand, for a moment after it changed.
    pub item_name: Option<RichText>,
    pub message: Option<OverlayMessage>,
    pub captions: Vec<Caption>,
}

impl HudPlayer {
    /// The value called `name` in a text, like `health` or `position.x`.
    fn value(&self, name: &str) -> Option<String> {
        let vector = |vector: DVec3, axis: &str| {
            Some(match axis {
                "x" => vector.x,
                "y" => vector.y,
                "z" => vector.z,
                _ => return None,
            })
        };
        if let Some((name, axis)) = name.split_once('.') {
            return match name {
                "position" => vector(self.position, axis).map(number),
                "block_position" => vector(self.position.floor(), axis).map(number),
                "velocity" => vector(self.velocity, axis).map(number),
                _ => None,
            };
        }
        let float = |value: f32| number(value.into());
        Some(match name {
            "name" | "username" => self.name.clone(),
            "dimension" => self.dimension.clone(),
            "game_mode" => self.game_mode.clone(),
            "yaw" => float(self.rotation.yaw),
            "pitch" => float(self.rotation.pitch),
            // Blocks per second, without falling.
            "speed" => number(self.velocity.x.hypot(self.velocity.z) * 20.0),
            "health" => float(self.health),
            "max_health" => float(self.max_health),
            "absorption" => float(self.absorption),
            "armor" => self.armor.to_string(),
            "food" => self.food.to_string(),
            "air" => self.air.to_string(),
            "level" => self.experience_level.to_string(),
            "ping" => self.ping.to_string(),
            "fps" => self.fps.to_string(),
            _ => return None,
        })
    }

    /// Puts values in place of their names in braces: `{fps} FPS`.
    pub fn fill(&self, text: &str) -> String {
        let mut filled = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            filled.push_str(&rest[..start]);
            rest = &rest[start..];
            let end = rest.find('}');
            match end.and_then(|end| Some((end, self.value(&rest[1..end])?))) {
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
        let player = HudPlayer {
            position: DVec3::new(1.5, 64.0, -3.25),
            fps: 144,
            ..HudPlayer::default()
        };
        for (text, expected) in [
            ("{fps} FPS", "144 FPS"),
            ("{position.x} {block_position.z} {position.y}", "1.50 -4 64"),
            ("{what} {fps", "{what} {fps"),
            ("{{fps}}", "{144}"),
        ] {
            assert_eq!(player.fill(text), expected);
        }
    }
}
