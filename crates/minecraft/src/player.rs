//! Reading the local player for events, and turning it.

use std::cell::Cell;

use client::event::ServerRotationEvent;
use client::modules::movement::{NoPush, PushBy};
use client::rotation::{MovementCorrection, PlayerLook};
use client::world::Shapes;
use client::{Client, DVec3, DirectionalInput, MovementKeys, PlayerState, PlayerView, Rotation};
use patchit::jni::refs::Reference;
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::java::java;
use crate::net::minecraft::client::gui::screens::LevelLoadingScreen;
use crate::net::minecraft::client::gui::screens::inventory::{
    AbstractContainerScreen, ContainerScreen, InventoryScreen,
};
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::client::{Minecraft, Options};
use crate::net::minecraft::world::entity::player::{Input, Player};
use crate::net::minecraft::world::entity::projectile::ProjectileUtil;
use crate::net::minecraft::world::entity::{Entity, EntitySelector};
use crate::net::minecraft::world::level::{
    BlockGetter, ClipContext, ClipContext_Block, ClipContext_Fluid,
};
use crate::net::minecraft::world::phys::{BlockHitResult, EntityHitResult, HitResult, Vec3};

// What the game's number options are.
patchit::java_class! {
    JavaDouble => java.lang.Double,
    methods { fn double_value() -> jdouble },
}

thread_local! {
    /// The keys the player holds, while the player's input has others to correct the
    /// movement.
    static HELD_INPUT: Cell<Option<DirectionalInput>> = const { Cell::new(None) };

    /// Where the item in use is used to, if a module wants that somewhere in particular.
    static USE_ROTATION: Cell<Option<Rotation>> = const { Cell::new(None) };
}

/// The local player, `None` outside of a world.
pub fn local_player<'local>(env: &mut Env<'local>) -> Result<Option<LocalPlayer<'local>>> {
    let player = Minecraft::get_instance(env)?.player(env)?;
    Ok((!player.is_null()).then_some(player))
}

/// The hotbar slot the player uses for the server.
pub fn selected_slot(env: &mut Env, player: &LocalPlayer) -> Result<usize> {
    let slot = match silent_slot() {
        Some(slot) => slot,
        None => {
            let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
            inventory.get_selected_slot(env)?
        }
    };
    Ok(slot.try_into().unwrap_or(0))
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
        eyes: dvec3(env, &eyes)?,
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

pub fn vec3<'local>(env: &mut Env<'local>, vector: DVec3) -> Result<Vec3<'local>> {
    let DVec3 { x, y, z } = vector;
    Ok(Vec3::new_double_double_double(env, x, y, z)?)
}

pub fn dvec3(env: &mut Env, vector: &Vec3) -> Result<DVec3> {
    Ok(DVec3::new(vector.x(env)?, vector.y(env)?, vector.z(env)?))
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
        Some(dvec3(env, &at)?)
    };
    let sensitivity = minecraft.options(env)?.sensitivity(env)?.get2(env)?;
    let container_open = is_container_open(env, minecraft)?;
    let entity: &Entity = player.as_ref();
    Ok(PlayerLook {
        view: player_view(env, player)?,
        last_rotation: Rotation::new(entity.y_rot_o(env)?, entity.x_rot_o(env)?),
        crosshair,
        sensitivity: env
            .cast_local::<JavaDouble>(sensitivity)?
            .double_value(env)?,
        container_open,
    })
}

/// Whether the inventory, a chest, ... is on the screen.
pub fn is_container_open(env: &mut Env, minecraft: &Minecraft) -> Result<bool> {
    is_screen_open::<AbstractContainerScreen>(env, minecraft)
}

/// Whether the survival inventory is on the screen.
pub fn is_inventory_open(env: &mut Env, minecraft: &Minecraft) -> Result<bool> {
    is_screen_open::<InventoryScreen>(env, minecraft)
}

/// Whether a chest is on the screen.
pub fn is_chest_open(env: &mut Env, minecraft: &Minecraft) -> Result<bool> {
    is_screen_open::<ContainerScreen>(env, minecraft)
}

/// Whether what is on the screen is a `T`.
fn is_screen_open<T: Reference>(env: &mut Env, minecraft: &Minecraft) -> Result<bool> {
    let screen = minecraft.gui(env)?.screen(env)?;
    Ok(!screen.is_null() && env.as_cast::<T>(&screen).is_ok())
}

/// Runs `f`, which uses an item, with that item used to `rotation`.
pub fn with_use_rotation<T>(rotation: Option<Rotation>, f: impl FnOnce() -> T) -> T {
    USE_ROTATION.set(rotation);
    let result = f();
    USE_ROTATION.set(None);
    result
}

/// Where the player uses items to, if not to where the camera looks.
pub fn use_rotation() -> Option<Rotation> {
    USE_ROTATION
        .get()
        .or_else(|| Client::get().rotations().current())
}

/// Whether a module keeps `by` from moving the player.
pub fn prevents_push(by: PushBy) -> bool {
    Client::get()
        .modules()
        .is_running_and(|no_push: &NoPush| no_push.prevents(by))
}

/// The hotbar slot the player uses instead of the selected one, if any.
pub fn silent_slot() -> Option<i32> {
    let slot = Client::get().hotbar().slot()?;
    slot.try_into().ok()
}

/// Lets modules decide what is left of a rotation the server set, once the player has it.
/// `camera` is the one before.
pub fn keep_camera(env: &mut Env, player: &LocalPlayer, camera: Rotation) -> Result<()> {
    let loading = java!(
        env,
        Minecraft::get_instance()
            .gui()
            .screen()
            .try_to::<LevelLoadingScreen>()
    );
    if loading.is_some() {
        return Ok(());
    }
    let rotation = player_view(env, player)?.rotation;
    let event = Client::get().bus().post(ServerRotationEvent {
        rotation,
        keep_camera: false,
    });
    if event.keep_camera {
        // That the server has its own rotation, or the camera's would only be sent once it
        // moves.
        player.set_y_rot_last(env, rotation.yaw)?;
        player.set_x_rot_last(env, rotation.pitch)?;
        let player: &Entity = player.as_ref();
        player.set_y_rot(env, camera.yaw)?;
        player.set_x_rot(env, camera.pitch)?;
        // Or the camera would turn back from the server's rotation.
        player.set_old_rot(env)?;
    }
    Ok(())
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
    entity: &Entity,
    rotation: Rotation,
    range: f64,
    partial_ticks: f32,
) -> Result<HitResult<'local>> {
    let from = entity.get_eye_position_float(env, partial_ticks)?;
    let to = rotation_end(env, &from, rotation, range)?;
    Ok(clip(env, entity, &from, &to, Shapes::Outline)?.into())
}

/// The first block between two points, whatever fluids are there too. Some blocks have
/// another shape for some entities.
pub fn clip<'local>(
    env: &mut Env<'local>,
    entity: &Entity,
    from: &Vec3,
    to: &Vec3,
    shapes: Shapes,
) -> Result<BlockHitResult<'local>> {
    let shapes = match shapes {
        Shapes::Outline => ClipContext_Block::outline(env)?,
        Shapes::Collider => ClipContext_Block::collider(env)?,
    };
    let fluids = ClipContext_Fluid::none(env)?;
    let context =
        ClipContext::new_vec3_vec3_block_fluid_entity(env, from, to, &shapes, &fluids, entity)?;
    let level = entity.level(env)?;
    Ok(AsRef::<BlockGetter>::as_ref(&level).clip(env, &context)?)
}

/// The entity that `rotation` looks at, whatever is in front of it; `null` without one.
pub fn pick_entity<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    rotation: Rotation,
    range: f64,
) -> Result<EntityHitResult<'local>> {
    let from = entity.get_eye_position(env)?;
    let to = rotation_end(env, &from, rotation, range)?;
    let offset = to.subtract_vec3(env, &from)?;
    let area = entity
        .get_bounding_box(env)?
        .expand_towards_vec3(env, &offset)?
        .inflate_double(env, 1.0)?;
    let filter = EntitySelector::can_be_picked(env)?;
    Ok(
        ProjectileUtil::get_entity_hit_result_entity_vec3_vec3_aabb_predicate_double(
            env,
            entity,
            &from,
            &to,
            &area,
            &filter,
            range * range,
        )?,
    )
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
