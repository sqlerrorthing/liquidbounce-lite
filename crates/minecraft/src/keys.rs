//! What the user does with the keys and the mouse, whatever modules and the game make of it.

use client::Client;
use client::event::AttackKeyEvent;
use client::input::mapped_button;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;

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
