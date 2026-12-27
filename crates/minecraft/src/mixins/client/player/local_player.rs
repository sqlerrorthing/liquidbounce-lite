use bindings::FromJava;
use client::event::{AutoJumpEvent, PlayerMoveEvent, PlayerTickEvent, SprintEvent, SprintSource};
use client::modules::movement::{Ignore, NoJumpDelay, PushBy, Sprint};
use client::modules::render::DoRender;
use client::{Client, DVec3, Rotation};
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::world::entity::{Entity, LivingEntity, MoverType};
use crate::net::minecraft::world::phys::{HitResult, Vec3};
use crate::player::{
    is_local_player, pick_block, pick_entity, player_state, prevents_push, view_vector,
};
use crate::{camera, reach};

#[mixin(target = LocalPlayer)]
pub struct LocalPlayerMixin;

#[mixin_impl]
impl LocalPlayerMixin {
    #[modify_expression_value(
        method = "aiStep",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;canStartSprinting()Z")
    )]
    fn start_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::MovementTick, original)
    }

    #[modify_expression_value(
        method = "aiStep",
        at = invoke("Lnet/minecraft/world/entity/player/Input;sprint()Z")
    )]
    fn start_sprint_by_key(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::MovementTick, original)
    }

    #[modify_expression_value(
        method = "shouldStopRunSprinting",
        at = field("Lnet/minecraft/client/player/LocalPlayer;horizontalCollision:Z", get)
    )]
    fn ignore_collision(original: bool) -> bool {
        original
            && !Client::get()
                .modules()
                .is_running_and(|sprint: &Sprint| sprint.ignores(Ignore::Collision))
    }

    /// Stops a sprint that a handler of the event does not want.
    #[modify_return_value(method = "shouldStopRunSprinting")]
    fn stop_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        Ok(original || !post(env, self, SprintSource::MovementTick, true)?)
    }

    #[modify_expression_value(
        method = "sendIsSprintingIfNeeded",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;isSprinting()Z")
    )]
    fn network_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::Network, original)
    }

    #[inject(
        method = "tick",
        at = invoke("Lnet/minecraft/client/player/AbstractClientPlayer;tick()V")
    )]
    fn tick(&self, env: &mut Env) -> Result<()> {
        let in_liquid = AsRef::<Entity>::as_ref(&**self).is_in_liquid(env)?;
        Client::get().bus().post(PlayerTickEvent { in_liquid });
        Client::get().timer().player_ticked();
        Ok(())
    }

    /// The jump comes later in the same tick, if this lets it.
    #[inject(method = "aiStep", at = head)]
    fn remove_jump_delay(&self, env: &mut Env) -> Result<()> {
        if Client::get()
            .modules()
            .is_running_and(|_: &NoJumpDelay| true)
        {
            AsRef::<LivingEntity>::as_ref(&**self).set_no_jump_delay(env, 0)?;
        }
        Ok(())
    }

    /// A block that the player is in pushes the player out.
    #[inject(method = "moveTowardsClosestSpace", at = head, cancellable)]
    fn push_out(env: &mut Env, _x: f64, _z: f64, ci: &mut CallbackInfo) -> Result<()> {
        if prevents_push(PushBy::Blocks) {
            ci.cancel(env)?;
        }
        Ok(())
    }

    #[inject(method = "move", at = head)]
    fn moved(env: &mut Env, _by: MoverType, movement: Vec3) -> Result<()> {
        let movement = DVec3::from_java(env, &movement)?;
        Client::get().bus().post(PlayerMoveEvent { movement });
        Ok(())
    }

    /// The jump key moves the free camera, and must not start to fly.
    #[modify_expression_value(
        method = "aiStep",
        at = field("Lnet/minecraft/world/entity/player/Abilities;mayfly:Z", get)
    )]
    fn prevent_flying(original: bool) -> bool {
        original && !camera::is_free()
    }

    /// The body does not turn while the camera is away, unless a module turns it.
    #[modify_variable(method = "sendPosition", at = store, name = "rot")]
    fn keep_rotation(rotated: bool) -> bool {
        rotated && (!camera::is_free() || Client::get().rotations().current().is_some())
    }

    /// What the server gets to know, on foot and in a vehicle.
    #[modify_expression_value(
        method = ["sendPosition", "sendChanges"],
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getYRot()F")
    )]
    fn sent_yaw(original: f32) -> f32 {
        let rotation = Client::get().rotations().current();
        rotation.map_or(original, |rotation| rotation.yaw)
    }

    #[modify_expression_value(
        method = ["sendPosition", "sendChanges"],
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getXRot()F")
    )]
    fn sent_pitch(original: f32) -> f32 {
        let rotation = Client::get().rotations().current();
        rotation.map_or(original, |rotation| rotation.pitch)
    }

    /// Accepting a teleport also tells the server a rotation, the camera's. The game does
    /// not count it as the last one it sent, so a rotation that stays the same would not be
    /// sent again.
    #[modify_expression_value(
        method = "sendPosition",
        at = field("Lnet/minecraft/client/player/LocalPlayer;yRotLast:F", get)
    )]
    fn last_sent_yaw(original: f32) -> f32 {
        let rotations = Client::get().rotations();
        let rotation = rotations.current().map(|_| rotations.server());
        rotation.map_or(original, |rotation| rotation.yaw)
    }

    #[modify_expression_value(
        method = "sendPosition",
        at = field("Lnet/minecraft/client/player/LocalPlayer;xRotLast:F", get)
    )]
    fn last_sent_pitch(original: f32) -> f32 {
        let rotations = Client::get().rotations();
        let rotation = rotations.current().map(|_| rotations.server());
        rotation.map_or(original, |rotation| rotation.pitch)
    }

    /// The block that the rotation looks at instead of the camera.
    #[modify_expression_value(
        method = "pick",
        at = invoke("Lnet/minecraft/world/entity/Entity;pick(DFZ)Lnet/minecraft/world/phys/HitResult;")
    )]
    fn picked_block<'env>(
        env: &mut Env<'env>,
        original: HitResult<'env>,
        camera: Entity<'env>,
        block_range: f64,
        entity_range: f64,
        partial_ticks: f32,
    ) -> Result<HitResult<'env>> {
        let rotation = pick_rotation();
        if let Some(range) = reach::through_walls()
            && is_local_player(env, &camera)?
        {
            let rotation = match rotation {
                Some(rotation) => rotation,
                None => Rotation::new(
                    camera.get_view_y_rot(env, partial_ticks)?,
                    camera.get_view_x_rot(env, partial_ticks)?,
                ),
            };
            let range = f64::from(range).min(entity_range);
            let hit = pick_entity(env, &camera, rotation, range)?;
            if !hit.is_null() {
                return Ok(hit.into());
            }
        }
        match rotation {
            Some(rotation) if is_local_player(env, &camera)? => {
                let range = block_range.max(entity_range);
                pick_block(env, &camera, rotation, range, partial_ticks)
            }
            _ => Ok(original),
        }
    }

    /// Where to look for entities.
    #[modify_expression_value(
        method = "pick",
        at = invoke("Lnet/minecraft/world/entity/Entity;getViewVector(F)Lnet/minecraft/world/phys/Vec3;")
    )]
    fn pick_direction<'env>(
        env: &mut Env<'env>,
        original: Vec3<'env>,
        camera: Entity<'env>,
        _block_range: f64,
        _entity_range: f64,
        _partial_ticks: f32,
    ) -> Result<Vec3<'env>> {
        match pick_rotation() {
            Some(rotation) if is_local_player(env, &camera)? => view_vector(env, rotation),
            _ => Ok(original),
        }
    }

    #[modify_return_value(method = "isAutoJumpEnabled")]
    fn auto_jump(allowed: bool) -> bool {
        Client::get().bus().post(AutoJumpEvent { allowed }).allowed
    }

    /// The totem that flies over the screen when it saved the player.
    #[inject(method = "displayItemActivation", at = head, cancellable)]
    fn hide_floating_item(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::FloatingItems)
    }
}

/// Where to look for what the player interacts with, if not where the camera looks. The
/// free camera's own view counts, whatever the body turns to.
fn pick_rotation() -> Option<Rotation> {
    if camera::interacts() {
        return None;
    }
    Client::get().rotations().current()
}

/// Emits a [`SprintEvent`] and returns what its handlers decided.
fn post(env: &mut Env, player: &LocalPlayer, source: SprintSource, sprint: bool) -> Result<bool> {
    let player = player_state(env, player)?;
    let event = Client::get().bus().post(SprintEvent {
        player,
        source,
        sprint,
    });
    Ok(event.sprint)
}
