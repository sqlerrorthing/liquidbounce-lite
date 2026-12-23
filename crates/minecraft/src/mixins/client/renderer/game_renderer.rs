use client::Client;
use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::GameRenderer;
use crate::net::minecraft::client::{CameraType, DeltaTracker};
use crate::player::{local_player, turn_camera};
use crate::{camera, shapes};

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

    #[inject(
        method = "extract",
        at = invoke("Lnet/minecraft/client/renderer/extract/LevelExtractor;extract(Lnet/minecraft/client/DeltaTracker;Lnet/minecraft/client/Camera;F)V", shift = after)
    )]
    fn remember_camera(&self, env: &mut Env, delta: DeltaTracker, _advances: bool) -> Result<()> {
        shapes::set_camera(env, self, &delta)
    }

    #[inject(
        method = "renderLevel",
        at = invoke("Lnet/minecraft/client/renderer/LevelRenderer;render(Lcom/mojang/blaze3d/resource/GraphicsResourceAllocator;ZLnet/minecraft/client/renderer/state/level/CameraRenderState;Lcom/mojang/renderpearl/api/buffers/GpuBufferSlice;Lorg/joml/Vector4f;ZZ)V", shift = after)
    )]
    fn draw_in_world(env: &mut Env) {
        shapes::draw_world(env);
    }

    #[inject(method = "renderLevel", at = tail)]
    fn draw_over_world(env: &mut Env) {
        shapes::draw_overlay(env);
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
