use patchit::Result;
use patchit::prelude::*;

use crate::camera;
use crate::net::minecraft::client::{Camera, CameraType};
use crate::net::minecraft::world::phys::Vec3;
use crate::player::vec3;

#[mixin(target = Camera)]
pub struct CameraMixin;

#[mixin_impl]
impl CameraMixin {
    #[inject(method = "tick", at = head)]
    fn update_perspective(env: &mut Env) -> Result<()> {
        camera::update_perspective(env)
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
                (vec3(env, position.x, position.y, position.z)?,)
            }
            None => (original,),
        })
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
