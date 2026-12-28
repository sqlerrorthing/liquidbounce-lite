use bindings::IntoJava;
use patchit::Result;
use patchit::prelude::*;

use crate::camera;
use crate::net::minecraft::client::{Camera, CameraType};
use crate::net::minecraft::world::phys::Vec3;

#[mixin(target = Camera)]
pub struct CameraMixin;

#[mixin_impl]
impl CameraMixin {
    #[inject(method = "tick", at = head)]
    fn update_perspective(&self, env: &mut Env) -> Result<()> {
        let entity = self.entity_field(env)?;
        camera::update_perspective(env, &entity)
    }

    #[modify_expression_value(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Options;getCameraType()Lnet/minecraft/client/CameraType;")
    )]
    fn perspective<'env>(
        env: &mut Env<'env>,
        original: CameraType<'env>,
    ) -> Result<CameraType<'env>> {
        camera::perspective(env, original)
    }

    #[modify_args(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;setRotation(FF)V")
    )]
    fn free_rotation(
        &self,
        env: &mut Env,
        yaw: f32,
        pitch: f32,
        _partial_ticks: f32,
    ) -> Result<(f32, f32)> {
        let entity = self.entity_field(env)?;
        Ok(match camera::free_camera(env, &entity)? {
            // `look_freely` turns it.
            Some(_) if camera::free_look().is_some() => (yaw, pitch),
            Some(camera) => (camera.rotation.yaw, camera.rotation.pitch),
            None => (yaw, pitch),
        })
    }

    #[modify_args(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;setPosition(DDD)V")
    )]
    fn free_position(
        &self,
        env: &mut Env,
        x: f64,
        y: f64,
        z: f64,
        partial_ticks: f32,
    ) -> Result<(f64, f64, f64)> {
        let entity = self.entity_field(env)?;
        Ok(match camera::free_camera(env, &entity)? {
            Some(camera) => {
                let position = camera.position_at(partial_ticks);
                (position.x, position.y, position.z)
            }
            None => (x, y, z),
        })
    }

    /// The same in a minecart, which has a way of its own to place the camera.
    #[modify_args(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;setPosition(Lnet/minecraft/world/phys/Vec3;)V")
    )]
    fn free_position_in_minecart<'env>(
        &self,
        env: &mut Env<'env>,
        original: Vec3<'env>,
        partial_ticks: f32,
    ) -> Result<(Vec3<'env>,)> {
        let entity = self.entity_field(env)?;
        Ok(match camera::free_camera(env, &entity)? {
            Some(camera) => {
                let position = camera.position_at(partial_ticks);
                (position.into_java(env)?,)
            }
            None => (original,),
        })
    }

    /// Turns the camera away from the player's rotation. What the game does next, it does
    /// from there: turning around for the view from the front, and moving back.
    #[inject(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;setPosition(DDD)V", shift = after)
    )]
    fn look_freely(&self, env: &mut Env, _partial_ticks: f32) -> Result<()> {
        camera::look_freely(env, self)
    }

    /// The same in a minecart.
    #[inject(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;setPosition(Lnet/minecraft/world/phys/Vec3;)V", shift = after)
    )]
    fn look_freely_in_minecart(&self, env: &mut Env, _partial_ticks: f32) -> Result<()> {
        camera::look_freely(env, self)
    }

    /// How far the camera moves back from the player.
    #[modify_expression_value(
        method = "alignWithEntity",
        at = invoke("Lnet/minecraft/client/Camera;getMaxZoom(F)F")
    )]
    fn distance(original: f32, partial_ticks: f32) -> f32 {
        camera::distance(partial_ticks).unwrap_or(original)
    }

    /// Shows the player's body.
    #[inject(method = "alignWithEntity", at = tail)]
    fn show_body(&self, env: &mut Env, _partial_ticks: f32) -> Result<()> {
        if camera::is_free() {
            self.set_detached(env, true)?;
        }
        Ok(())
    }

    /// Like for a spectator, the world is not culled when the camera is inside a block.
    #[modify_expression_value(
        method = "extractRenderState",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;isSpectator()Z")
    )]
    fn see_through_blocks(original: bool) -> bool {
        original || camera::is_free()
    }
}
