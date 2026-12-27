//! [`Game`].

use bindings::java::java;
use bindings::net::minecraft::client::{KeyMapping, Minecraft};
use bindings::{Env, FromJava, Result, java_object};

use crate::hud::RichText;

/// What belongs to the game itself, whatever world it is in.
#[derive(Debug)]
pub struct Game;

/// A key or button of the game's settings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Key {
    pub label: String,
    pub is_down: bool,
}

impl<'local> FromJava<'local, KeyMapping<'local>> for Key {
    fn from_java(env: &mut Env<'local>, java: KeyMapping<'local>) -> Result<Self> {
        let label = java!(env, java.get_translated_key_message().get_string());
        Ok(Self {
            label: String::from_java(env, label)?,
            is_down: java.is_down(env)?,
        })
    }
}

#[java_object]
impl Game {
    pub fn fps() -> u32 {
        Minecraft::get_instance().get_fps()
    }

    pub fn forward_key() -> Key {
        Minecraft::get_instance().options().key_up()
    }

    pub fn left_key() -> Key {
        Minecraft::get_instance().options().key_left()
    }

    pub fn back_key() -> Key {
        Minecraft::get_instance().options().key_down()
    }

    pub fn right_key() -> Key {
        Minecraft::get_instance().options().key_right()
    }

    pub fn jump_key() -> Key {
        Minecraft::get_instance().options().key_jump()
    }

    /// The name of the item in the hand, for a moment after it changed.
    pub fn item_name(env: &mut Env) -> Result<Option<RichText>> {
        let hud = java!(env, Minecraft::get_instance().gui().hud());
        let stack = hud.last_tool_highlight(env)?;
        if hud.tool_highlight_timer(env)? <= 0 || stack.is_empty(env)? {
            return Ok(None);
        }
        let name = stack.get_styled_hover_name(env)?;
        RichText::from_java(env, name).map(Some)
    }

    /// What a server or the game writes above the hotbar.
    pub fn overlay_message(env: &mut Env) -> Result<Option<RichText>> {
        let hud = java!(env, Minecraft::get_instance().gui().hud());
        let message = hud.overlay_message_string(env)?;
        if hud.overlay_message_time(env)? <= 0 || message.is_null() {
            return Ok(None);
        }
        RichText::from_java(env, message).map(Some)
    }
}
