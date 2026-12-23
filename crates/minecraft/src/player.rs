//! Reading the local player for events.

use client::{DirectionalInput, MovementKeys, PlayerState, PlayerView, Rotation};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::client::{Minecraft, Options};
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::entity::player::Input;
use crate::net::minecraft::world::phys::Vec3;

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

pub fn player_view(env: &mut Env, player: &LocalPlayer) -> Result<PlayerView> {
    let player: &Entity = player.as_ref();
    let eyes = player.get_eye_position(env)?;
    Ok(PlayerView {
        eyes: client::Vec3::new(eyes.x(env)?, eyes.y(env)?, eyes.z(env)?),
        rotation: Rotation::new(player.get_y_rot(env)?, player.get_x_rot(env)?),
    })
}

/// The movement keys that are down.
pub fn movement_keys(env: &mut Env, options: &Options) -> Result<MovementKeys> {
    Ok(MovementKeys {
        input: DirectionalInput {
            forwards: options.key_up(env)?.is_down(env)?,
            backwards: options.key_down(env)?.is_down(env)?,
            left: options.key_left(env)?.is_down(env)?,
            right: options.key_right(env)?.is_down(env)?,
        },
        jump: options.key_jump(env)?.is_down(env)?,
        sneak: options.key_shift(env)?.is_down(env)?,
    })
}

pub fn vec3<'local>(env: &mut Env<'local>, x: f64, y: f64, z: f64) -> Result<Vec3<'local>> {
    Ok(Vec3::new_double_double_double(env, x, y, z)?)
}
