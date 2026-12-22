//! Reading the local player for events.

use client::{DirectionalInput, PlayerState};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::world::entity::player::Input;

/// The local player, `None` outside of a world.
pub fn local_player<'local>(env: &mut Env<'local>) -> Result<Option<LocalPlayer<'local>>> {
    let player = Minecraft::get_instance(env)?.player(env)?;
    Ok((!player.is_null()).then_some(player))
}

pub fn is_local_player<'local>(
    env: &mut Env<'local>,
    object: impl AsRef<JObject<'local>>,
) -> Result<bool> {
    Ok(match local_player(env)? {
        Some(player) => env.is_same_object(&player, object.as_ref())?,
        None => false,
    })
}

pub fn directional_input(env: &mut Env, input: &Input) -> Result<DirectionalInput> {
    Ok(DirectionalInput {
        forwards: input.forward(env)?,
        backwards: input.backward(env)?,
        left: input.left(env)?,
        right: input.right(env)?,
    })
}

pub fn player_state(env: &mut Env, player: &LocalPlayer) -> Result<PlayerState> {
    let input = player.input(env)?.key_presses(env)?;
    Ok(PlayerState {
        input: directional_input(env, &input)?,
        sneaking: player.is_shift_key_down(env)?,
        slowed_by_item: player.is_slow_due_to_using_item(env)?,
    })
}
