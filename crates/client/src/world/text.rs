//! The game's text with its styles.

use bindings::java::for_each;
use bindings::net::minecraft::network::chat::Component;
use bindings::{Env, FromJava, Result};

use crate::hud::{RichText, Span};

impl<'local> FromJava<'local, &Component<'_>> for RichText {
    fn from_java(env: &mut Env<'local>, java: &Component) -> Result<Self> {
        env.with_local_frame(32, |env| {
            let parts = java.to_flat_list(env)?;
            let mut rich = Self::default();
            for_each(env, parts, |env, part| {
                let part = env.cast_local::<Component>(part)?;
                let style = part.get_style(env)?;
                let color = style.get_color(env)?;
                let color = if color.is_null() {
                    None
                } else {
                    let [_, r, g, b] = color.get_value(env)?.to_be_bytes();
                    Some(configuration::Color::rgb(r, g, b))
                };
                rich.push(Span {
                    text: part.get_string(env)?.try_to_string(env)?,
                    color,
                    bold: style.is_bold(env)?,
                    underlined: style.is_underlined(env)?,
                    strikethrough: style.is_strikethrough(env)?,
                });
                Ok(())
            })?;
            Ok(rich)
        })
    }
}

impl<'local> FromJava<'local, Component<'local>> for RichText {
    fn from_java(env: &mut Env<'local>, java: Component<'local>) -> Result<Self> {
        Self::from_java(env, &java)
    }
}
