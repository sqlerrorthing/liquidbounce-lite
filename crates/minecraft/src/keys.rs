//! What the user does with the keys and the mouse, whatever modules and the game make of it.

use std::cell::Cell;

use client::Client;
use client::event::AttackKeyEvent;
use patchit::{Env, Result};

use crate::com::mojang::blaze3d::platform::{InputConstants, InputConstants_Type};
use crate::net::minecraft::client::{KeyMapping, Minecraft};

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
fn mapped_button(env: &mut Env, mapping: &KeyMapping) -> Result<Option<i32>> {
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
    Ok(match mapped_button(env, mapping)? {
        Some(button) => BUTTONS.get() & button_bit(button) != 0,
        None => {
            let key = mapping.key(env)?.get_value(env)?;
            InputConstants::is_key_down(env, key)?
        }
    })
}

/// Called when a button of the mouse goes down.
pub fn button_pressed(env: &mut Env, minecraft: &Minecraft, button: i32) -> Result<()> {
    let attack = minecraft.options(env)?.key_attack(env)?;
    if mapped_button(env, &attack)? == Some(button) {
        attack_pressed(env, minecraft)?;
    }
    Ok(())
}

/// Called when the key that attacks goes down.
pub fn attack_pressed(env: &mut Env, minecraft: &Minecraft) -> Result<()> {
    let client = Client::get();
    client.input().attack_pressed();
    if minecraft.gui(env)?.screen(env)?.is_null() {
        client.bus().post(AttackKeyEvent);
    }
    Ok(())
}
