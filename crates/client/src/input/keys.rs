//! Which keys and buttons the user holds down, whatever modules and the game make of it.

use std::cell::Cell;

use bindings::com::mojang::blaze3d::platform::{InputConstants, InputConstants_Type};
use bindings::net::minecraft::client::KeyMapping;
use bindings::{Env, Result};
use module::{InputDevice, Key};

thread_local! {
    /// The buttons of the mouse that are down, a bit for each: the game only knows some.
    static BUTTONS: Cell<u32> = const { Cell::new(0) };
}

fn button_bit(button: i32) -> u32 {
    let button = button.try_into().ok();
    button
        .and_then(|button| 1_u32.checked_shl(button))
        .unwrap_or(0)
}

/// Called when a button of the mouse goes down or up.
pub fn button_changed(button: i32, is_down: bool) {
    let buttons = BUTTONS.get();
    BUTTONS.set(if is_down {
        buttons | button_bit(button)
    } else {
        buttons & !button_bit(button)
    });
}

/// The button of the mouse a mapping stands for, if it is no key.
pub fn mapped_button(env: &mut Env, mapping: &KeyMapping) -> Result<Option<i32>> {
    let key = mapping.key(env)?;
    let kind = key.get_type(env)?;
    let mouse = InputConstants_Type::mouse(env)?;
    Ok(if env.is_same_object(&kind, &mouse)? {
        Some(key.get_value(env)?)
    } else {
        None
    })
}

/// Whether the user holds a key or button down, also while a screen is open.
pub fn is_held(env: &mut Env, mapping: &KeyMapping) -> Result<bool> {
    let key = match mapped_button(env, mapping)? {
        Some(button) => Key::mouse(button),
        None => Key::keyboard(mapping.key(env)?.get_value(env)?),
    };
    is_key_held(env, key)
}

/// The same for a key of a setting.
pub fn is_key_held(env: &mut Env, key: Key) -> Result<bool> {
    Ok(match key.device {
        InputDevice::Mouse => BUTTONS.get() & button_bit(key.code) != 0,
        InputDevice::Keyboard => InputConstants::is_key_down(env, key.code)?,
    })
}
