//! What modules do to the game's camera.

use std::cell::Cell;

use bindings::{FromJava, IntoJava};
use client::event::{Perspective, PerspectiveEvent};
use client::modules::render::{Camera, FreeCam, FreeLook};
use client::world::{Shapes, clip};
use client::{Client, DVec3, Rotation};
use patchit::{Env, Result};

use crate::net::minecraft::client::{Camera as GameCamera, CameraType, Minecraft};
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::phys::HitResult;
use crate::player::is_local_player;

/// How far away the block may be that a middle click moves the camera to.
const TELEPORT_RANGE: f64 = 200.0;

thread_local! {
    /// The perspective of this tick, if it is not the player's choice.
    static PERSPECTIVE: Cell<Option<Perspective>> = const { Cell::new(None) };
}

/// Lets modules pick the perspective of this tick.
pub fn update_perspective(env: &mut Env) -> Result<()> {
    let camera = Minecraft::get_instance(env)?
        .options(env)?
        .get_camera_type(env)?;
    let chosen = if camera.is_first_person(env)? {
        Perspective::FirstPerson
    } else if camera.is_mirrored(env)? {
        Perspective::ThirdPersonFront
    } else {
        Perspective::ThirdPersonBack
    };
    let event = Client::get().bus().post(PerspectiveEvent {
        perspective: chosen,
    });
    PERSPECTIVE.set((event.perspective != chosen).then_some(event.perspective));
    Ok(())
}

/// The perspective to use instead of `original`, the player's choice.
pub fn perspective<'local>(
    env: &mut Env<'local>,
    original: CameraType<'local>,
) -> Result<CameraType<'local>> {
    Ok(match PERSPECTIVE.get() {
        None => original,
        Some(Perspective::FirstPerson) => CameraType::first_person(env)?,
        Some(Perspective::ThirdPersonBack) => CameraType::third_person_back(env)?,
        Some(Perspective::ThirdPersonFront) => CameraType::third_person_front(env)?,
    })
}

/// Whether the camera is out of the player's body.
pub fn is_free() -> bool {
    Client::get()
        .modules()
        .is_running_and(|free_cam: &FreeCam| free_cam.camera().is_some())
}

/// Whether the player interacts with what the free camera looks at.
pub fn interacts() -> bool {
    Client::get().modules().is_running_and(FreeCam::interacts)
}

/// The camera of `entity`, if it is the player and the camera is out of its body.
pub fn free_camera<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
) -> Result<Option<Camera>> {
    let camera = find_camera(|_| true);
    Ok(match camera {
        Some(camera) if is_local_player(env, entity)? => Some(camera),
        _ => None,
    })
}

fn find_camera(filter: impl FnOnce(&FreeCam) -> bool) -> Option<Camera> {
    let free_cam = Client::get().modules().get::<FreeCam>()?;
    let free_cam = free_cam.read()?;
    free_cam.camera().copied().filter(|_| filter(&free_cam))
}

/// Where the camera looks while the player looks somewhere else.
pub fn free_look() -> Option<Rotation> {
    let free_look = Client::get().modules().get::<FreeLook>()?;
    free_look.read()?.rotation()
}

/// Turns the game's camera to where the user looks, if the player does not look there.
pub fn look_freely(env: &mut Env, camera: &GameCamera) -> Result<()> {
    if let Some(rotation) = free_look() {
        camera.set_rotation(env, rotation.yaw, rotation.pitch)?;
    }
    Ok(())
}

/// Runs `f` while `entity` is where the camera is, so that what `f` looks for is found
/// from there. Without a free camera, or if it does not interact, just runs `f`.
pub fn from_camera<'local, T>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    f: impl FnOnce(&mut Env<'local>) -> Result<T>,
) -> Result<T> {
    let camera = match find_camera(FreeCam::interacts) {
        Some(camera) if is_local_player(env, entity)? => camera,
        _ => return f(env),
    };

    let position = entity.position_field(env)?;
    let bounds = entity.bb(env)?;
    let last = (entity.xo(env)?, entity.yo(env)?, entity.zo(env)?);
    let rotation = (entity.y_rot(env)?, entity.x_rot(env)?);
    let last_rotation = (entity.y_rot_o(env)?, entity.x_rot_o(env)?);

    let eye_height = f64::from(entity.get_eye_height(env)?);
    let (new, new_last) = (camera.position, camera.last_position);
    let new_position = new.with_y(new.y - eye_height).into_java(env)?;
    let offset = new_position.subtract_vec3(env, &position)?;
    let new_bounds = bounds.move__vec3(env, &offset)?;

    let moved = (|| {
        entity.set_position_field(env, &new_position)?;
        entity.set_bb(env, &new_bounds)?;
        set_last_position(
            env,
            entity,
            (new_last.x, new_last.y - eye_height, new_last.z),
        )?;
        let new_rotation = (camera.rotation.yaw, camera.rotation.pitch);
        set_rotation(env, entity, new_rotation, new_rotation)?;
        f(env)
    })();

    // JNI does little while an exception is thrown, so it waits for the body to be back.
    let exception = env.exception_occurred();
    env.exception_clear();
    entity.set_position_field(env, &position)?;
    entity.set_bb(env, &bounds)?;
    set_last_position(env, entity, last)?;
    set_rotation(env, entity, rotation, last_rotation)?;
    if let Some(exception) = exception {
        env.throw(exception)?;
    }
    moved
}

fn set_last_position(env: &mut Env, entity: &Entity, (x, y, z): (f64, f64, f64)) -> Result<()> {
    entity.set_xo(env, x)?;
    entity.set_yo(env, y)?;
    entity.set_zo(env, z)?;
    Ok(())
}

fn set_rotation(
    env: &mut Env,
    entity: &Entity,
    (yaw, pitch): (f32, f32),
    (last_yaw, last_pitch): (f32, f32),
) -> Result<()> {
    entity.set_y_rot2(env, yaw)?;
    entity.set_x_rot2(env, pitch)?;
    entity.set_y_rot_o(env, last_yaw)?;
    entity.set_x_rot_o(env, last_pitch)?;
    Ok(())
}

/// A middle click: moves the camera to the block it looks at.
pub fn teleport(env: &mut Env, minecraft: &Minecraft) -> Result<()> {
    let Some(camera) = find_camera(|free_cam| free_cam.mid_click_camera_teleport) else {
        return Ok(());
    };
    let entity = minecraft.get_camera_entity(env)?;
    if entity.is_null() {
        return Ok(());
    }
    let from = camera.position.into_java(env)?;
    let to = camera.position + camera.rotation.direction_vector() * TELEPORT_RANGE;
    let to = to.into_java(env)?;
    let hit = clip(env, &entity, &from, &to, Shapes::Outline)?;
    let hit = AsRef::<HitResult>::as_ref(&hit).get_location(env)?;
    let target = DVec3::from_java(env, &hit)?;
    Client::get()
        .modules()
        .with_mut(|free_cam: &mut FreeCam| free_cam.teleport_camera(target));
    Ok(())
}
