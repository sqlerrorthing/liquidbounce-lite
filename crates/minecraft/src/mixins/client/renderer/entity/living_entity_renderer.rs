use client::modules::render::{BodyPart, Rotations};
use client::{Client, Rotation};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::camera;
use crate::net::minecraft::client::renderer::entity::LivingEntityRenderer;
use crate::net::minecraft::client::renderer::entity::state::LivingEntityRenderState;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::player::is_local_player;

#[mixin(target = LivingEntityRenderer)]
pub struct LivingEntityRendererMixin;

#[mixin_impl]
impl LivingEntityRendererMixin {
    #[modify_expression_value(
        method = "extractRenderState(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;F)V",
        at = invoke("Lnet/minecraft/client/renderer/entity/LivingEntityRenderer;solveBodyRot(Lnet/minecraft/world/entity/LivingEntity;FF)F")
    )]
    fn body_yaw(
        env: &mut Env,
        original: f32,
        entity: LivingEntity,
        _state: LivingEntityRenderState,
        partial_ticks: f32,
    ) -> Result<f32> {
        let camera = Rotation::new(original, 0.0);
        Ok(model(env, &entity, BodyPart::Body, partial_ticks, camera)?.yaw)
    }

    #[modify_expression_value(
        method = "extractRenderState(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;F)V",
        at = invoke("Lnet/minecraft/util/Mth;rotLerp(FFF)F")
    )]
    fn head_yaw(
        env: &mut Env,
        original: f32,
        entity: LivingEntity,
        _state: LivingEntityRenderState,
        partial_ticks: f32,
    ) -> Result<f32> {
        let camera = Rotation::new(original, 0.0);
        Ok(model(env, &entity, BodyPart::Head, partial_ticks, camera)?.yaw)
    }

    #[modify_expression_value(
        method = "extractRenderState(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;F)V",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getXRot(F)F")
    )]
    fn head_pitch(
        env: &mut Env,
        original: f32,
        entity: LivingEntity,
        _state: LivingEntityRenderState,
        partial_ticks: f32,
    ) -> Result<f32> {
        let camera = Rotation::new(0.0, original);
        Ok(model(env, &entity, BodyPart::Head, partial_ticks, camera)?.pitch)
    }

    /// The game hides the name of the entity it looks from. The free camera sees it.
    #[modify_expression_value(
        method = "shouldShowName(Lnet/minecraft/world/entity/LivingEntity;D)Z",
        at = invoke("Lnet/minecraft/client/Minecraft;getCameraEntity()Lnet/minecraft/world/entity/Entity;")
    )]
    fn show_own_name(original: Entity<'_>) -> Entity<'_> {
        if camera::is_free() {
            Entity::null()
        } else {
            original
        }
    }
}

/// How to show `part` of an entity: like the server sees it, if it is the local player's.
fn model(
    env: &mut Env,
    entity: &LivingEntity,
    part: BodyPart,
    partial_ticks: f32,
    camera: Rotation,
) -> Result<Rotation> {
    let client = Client::get();
    let rotation = client.rotations().model(partial_ticks, camera);
    let turns = rotation != camera
        && is_local_player(env, entity)?
        && client
            .modules()
            .is_running_and(|rotations: &Rotations| rotations.turns(part));
    Ok(if turns { rotation } else { camera })
}
