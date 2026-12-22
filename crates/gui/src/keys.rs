//! GPUI's names of the keys.

use gpui::{Modifiers, MouseButton, NavigationDirection};
use module::{InputDevice, keys};

/// The key without what the modifiers do to it. Text does not come from here.
pub(crate) fn name(code: i32) -> String {
    match code {
        keys::ENTER | keys::KEYPAD_ENTER => "enter",
        keys::ESCAPE => "escape",
        keys::BACKSPACE => "backspace",
        keys::TAB => "tab",
        keys::SPACE => "space",
        keys::INSERT => "insert",
        keys::DELETE => "delete",
        keys::HOME => "home",
        keys::END => "end",
        keys::PAGE_UP => "pageup",
        keys::PAGE_DOWN => "pagedown",
        keys::LEFT => "left",
        keys::RIGHT => "right",
        keys::UP => "up",
        keys::DOWN => "down",
        _ => return keys::name(InputDevice::Keyboard, code).to_lowercase(),
    }
    .to_owned()
}

/// Keys that are only modifiers; GPUI has events of their own for them.
pub(crate) const fn is_modifier(code: i32) -> bool {
    matches!(
        code,
        keys::LEFT_CONTROL..=keys::RIGHT_SUPER | keys::CAPS_LOCK
    )
}

/// Reads SDL's bit set of the modifiers that are held.
pub(crate) const fn modifiers(bits: i32) -> Modifiers {
    Modifiers {
        shift: bits & 0x0003 != 0,
        control: bits & 0x00C0 != 0,
        alt: bits & 0x0300 != 0,
        platform: bits & 0x0C00 != 0,
        function: false,
    }
}

pub(crate) const fn mouse_button(code: i32) -> Option<MouseButton> {
    Some(match code {
        keys::MOUSE_LEFT => MouseButton::Left,
        keys::MOUSE_MIDDLE => MouseButton::Middle,
        keys::MOUSE_RIGHT => MouseButton::Right,
        4 => MouseButton::Navigate(NavigationDirection::Back),
        5 => MouseButton::Navigate(NavigationDirection::Forward),
        _ => return None,
    })
}
