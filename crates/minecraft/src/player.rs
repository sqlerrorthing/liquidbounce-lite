//! Reading the local player for events, and turning it.

use std::cell::Cell;

use client::rotation::{MovementCorrection, PlayerLook};
use client::{Client, DirectionalInput, MovementKeys, PlayerState, PlayerView, Rotation};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::gui::screens::inventory::AbstractContainerScreen;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::client::{Minecraft, Options};
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::entity::player::Input;
use crate::net::minecraft::world::level::{
    BlockGetter, ClipContext, ClipContext_Block, ClipContext_Fluid,
};
use crate::net::minecraft::world::phys::{HitResult, Vec3};

// What the game's number options are.
patchit::java_class! {
    JavaDouble => java.lang.Double,
    methods { fn double_value() -> jdouble },
}

thread_local! {
    /// The keys the player holds, while the player's input has others to correct the
    /// movement.
    static HELD_INPUT: Cell<Option<DirectionalInput>> = const { Cell::new(None) };
}

/// The local player, `None` outside of a world.
pub fn local_player<'local>(env: &mut Env<'local>) -> Result<Option<LocalPlayer<'local>>> {
    let player = Minecraft::get_instance(env)?.player(env)?;
    Ok((!player.is_null()).then_some(player))
}

pub fn is_local_player<'object>(
    env: &mut Env,
    object: impl AsRef<JObject<'object>>,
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
    let input = match HELD_INPUT.get() {
        Some(input) => input,
        None => {
            let input = player.input(env)?.key_presses(env)?;
            directional_input(env, &input)?
        }
    };
    Ok(PlayerState {
        input,
        sneaking: player.is_shift_key_down(env)?,
        slowed_by_item: player.is_slow_due_to_using_item(env)?,
    })
}

pub fn player_view(env: &mut Env, player: &LocalPlayer) -> Result<PlayerView> {
    let player: &Entity = player.as_ref();
    let eyes = player.get_eye_position(env)?;
    Ok(PlayerView {
        eyes: client::DVec3::new(eyes.x(env)?, eyes.y(env)?, eyes.z(env)?),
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

/// Lets the rotation manager turn, in a world.
pub fn update_rotation(env: &mut Env, minecraft: &Minecraft) -> Result<()> {
    let Some(player) = local_player(env)? else {
        return Ok(());
    };
    let look = player_look(env, minecraft, &player)?;
    let client = Client::get();
    if let Some(yaw) = client.rotations().update(client.bus(), look) {
        AsRef::<Entity>::as_ref(&player).set_y_rot(env, yaw)?;
        player.set_y_bob(env, yaw)?;
        player.set_y_bob_o(env, yaw)?;
    }
    Ok(())
}

fn player_look(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<PlayerLook> {
    let hit = minecraft.hit_result(env)?;
    let crosshair = if hit.is_null() {
        None
    } else {
        let at = hit.get_location(env)?;
        Some(client::DVec3::new(at.x(env)?, at.y(env)?, at.z(env)?))
    };
    let sensitivity = minecraft.options(env)?.sensitivity(env)?.get2(env)?;
    let screen = minecraft.gui(env)?.screen(env)?;
    let entity: &Entity = player.as_ref();
    Ok(PlayerLook {
        view: player_view(env, player)?,
        last_rotation: Rotation::new(entity.y_rot_o(env)?, entity.x_rot_o(env)?),
        crosshair,
        sensitivity: env
            .cast_local::<JavaDouble>(sensitivity)?
            .double_value(env)?,
        container_open: !screen.is_null()
            && env.cast_local::<AbstractContainerScreen>(screen).is_ok(),
    })
}

/// Looks somewhere with the camera itself, as if the mouse did it.
pub fn turn_camera(env: &mut Env, player: &LocalPlayer, rotation: Rotation) -> Result<()> {
    let entity: &Entity = player.as_ref();
    let (yaw, pitch) = (entity.get_y_rot(env)?, entity.get_x_rot(env)?);
    entity.set_y_rot_o(env, yaw)?;
    entity.set_x_rot_o(env, pitch)?;
    player.set_y_bob(env, yaw)?;
    player.set_y_bob_o(env, yaw)?;
    entity.set_y_rot(env, rotation.yaw)?;
    entity.set_x_rot(env, rotation.pitch)?;
    Ok(())
}

/// The rotation that moves `entity`, if it is the local player and has another one than
/// the camera.
pub fn corrected<'object>(
    env: &mut Env,
    entity: impl AsRef<JObject<'object>>,
) -> Result<Option<Rotation>> {
    let rotation = Client::get().rotations().corrected();
    Ok(match rotation {
        Some(rotation) if is_local_player(env, entity)? => Some(rotation),
        _ => None,
    })
}

/// The keys to press for the player to go where `input` goes seen from the camera, with
/// [`MovementCorrection::Silent`].
pub fn correct_input(env: &mut Env, input: DirectionalInput) -> Result<DirectionalInput> {
    HELD_INPUT.set(None);
    let rotations = Client::get().rotations();
    let is_silent = rotations
        .active_target()
        .is_some_and(|target| target.movement_correction == MovementCorrection::Silent);
    let Some(rotation) = rotations.current().filter(|_| is_silent) else {
        return Ok(input);
    };
    let Some(player) = local_player(env)? else {
        return Ok(input);
    };
    let camera = AsRef::<Entity>::as_ref(&player).get_y_rot(env)?;
    HELD_INPUT.set(Some(input));
    Ok(input.turned(camera - rotation.yaw))
}

/// The direction of a rotation, calculated by the game like on the server.
pub fn view_vector<'local>(env: &mut Env<'local>, rotation: Rotation) -> Result<Vec3<'local>> {
    Ok(Entity::calculate_view_vector(
        env,
        rotation.pitch,
        rotation.yaw,
    )?)
}

/// What `Entity.pick` finds, with another rotation.
pub fn pick_block<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    rotation: Rotation,
    range: f64,
    partial_ticks: f32,
) -> Result<HitResult<'local>> {
    let from = entity.get_eye_position_float(env, partial_ticks)?;
    let to = rotation_end(env, &from, rotation, range)?;
    let (block, fluid) = (
        ClipContext_Block::outline(env)?,
        ClipContext_Fluid::none(env)?,
    );
    let context =
        ClipContext::new_vec3_vec3_block_fluid_entity(env, &from, &to, &block, &fluid, entity)?;
    let level = entity.level(env)?;
    let hit = env.cast_local::<BlockGetter>(level)?.clip(env, &context)?;
    Ok(hit.into())
}

fn rotation_end<'local>(
    env: &mut Env<'local>,
    from: &Vec3<'local>,
    rotation: Rotation,
    range: f64,
) -> Result<Vec3<'local>> {
    let offset = view_vector(env, rotation)?.scale(env, range)?;
    Ok(from.add_vec3(env, &offset)?)
}
