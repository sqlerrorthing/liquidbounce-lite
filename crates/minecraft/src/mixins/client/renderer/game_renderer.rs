use client::Client;
use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::camera;
use crate::net::minecraft::client::renderer::GameRenderer;
use crate::net::minecraft::client::{CameraType, DeltaTracker};
use crate::player::{local_player, turn_camera};

#[mixin(target = GameRenderer)]
pub struct GameRendererMixin;

#[mixin_impl]
impl GameRendererMixin {
    #[modify_expression_value(
        method = "extractOptions",
        at = invoke("Lnet/minecraft/client/Options;getCameraType()Lnet/minecraft/client/CameraType;")
    )]
    fn perspective<'env>(
        env: &mut Env<'env>,
        original: CameraType<'env>,
    ) -> Result<CameraType<'env>> {
        camera::perspective(env, original)
    }

    /// Turns the player with a rotation that changes the look, before the camera follows.
    #[inject(method = "update", at = head)]
    fn change_look(env: &mut Env, delta: DeltaTracker) -> Result<()> {
        let partial_ticks = delta.get_game_time_delta_partial_tick(env, false)?;
        let Some(rotation) = Client::get().rotations().camera(partial_ticks) else {
            return Ok(());
        };
        match local_player(env)? {
            Some(player) => turn_camera(env, &player, rotation),
            None => Ok(()),
        }
    }

    /// How much a portal or nausea distorts the world.
    #[modify_expression_value(
        method = "renderLevel",
        at = invoke("Ljava/lang/Math;max(FF)F", ordinal = 0)
    )]
    fn distortion(original: f32) -> f32 {
        if hides(DoRender::Nausea) {
            0.0
        } else {
            original
        }
    }
}
