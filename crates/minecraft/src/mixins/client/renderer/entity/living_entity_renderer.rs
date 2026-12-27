use client::modules::render::{BodyPart, DoRender, Rotations};
use client::{Client, Rotation};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::anti_blind::hides;
use crate::camera;
use crate::chams;
use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::net::minecraft::client::model::Model;
use crate::net::minecraft::client::renderer::SubmitNodeCollector;
use crate::net::minecraft::client::renderer::entity::LivingEntityRenderer;
use crate::net::minecraft::client::renderer::entity::state::{
    EntityRenderState, LivingEntityRenderState,
};
use crate::net::minecraft::client::renderer::rendertype::{RenderType, RenderTypes};
use crate::net::minecraft::client::renderer::texture::UvMapping;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::player::is_local_player;
use crate::true_sight;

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

    #[inject(
        method = "submit(Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V",
        at = head,
        cancellable
    )]
    fn hide_invisible(
        env: &mut Env,
        #[local(args_only)] state: LivingEntityRenderState,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if hides(DoRender::InvisibleEntities)
            && AsRef::<EntityRenderState>::as_ref(&state).is_invisible(env)?
        {
            ci.cancel(env)?;
        }
        Ok(())
    }

    #[inject(
        method = "extractRenderState(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;F)V",
        at = return
    )]
    fn track_entity(
        env: &mut Env,
        entity: LivingEntity,
        state: LivingEntityRenderState,
        _partial_ticks: f32,
    ) -> Result<()> {
        let state = AsRef::<EntityRenderState>::as_ref(&state);
        chams::track_entity(env, entity.as_ref(), state)?;
        true_sight::track_entity(env, entity.as_ref(), state)
    }

    #[modify_expression_value(
        method = "getRenderType",
        at = invoke("Lnet/minecraft/client/model/EntityModel;renderType(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/client/renderer/rendertype/RenderType;")
    )]
    fn track_model(
        env: &mut Env,
        original: RenderType,
        #[local(args_only)] state: LivingEntityRenderState,
    ) -> Result<RenderType> {
        chams::track_model(env, AsRef::<EntityRenderState>::as_ref(&state), &original)?;
        Ok(original)
    }

    /// The game has no way to draw an invisible entity that does not glow.
    #[modify_return_value(method = "getRenderType", at = return)]
    fn reveal<'env>(
        &self,
        env: &mut Env<'env>,
        original: RenderType<'env>,
        state: LivingEntityRenderState<'env>,
        show_body: bool,
        translucent: bool,
        show_outline: bool,
    ) -> Result<RenderType<'env>> {
        let state_base = AsRef::<EntityRenderState>::as_ref(&state);
        if show_body || translucent || show_outline || !true_sight::shows(env, state_base)? {
            return Ok(original);
        }
        // Its layers ask for this one.
        state_base.set_is_invisible(env, false)?;
        let texture = self.get_texture_location(env, &state)?;
        Ok(RenderTypes::entity_translucent_cull(env, &texture)?)
    }

    #[wrap_operation(
        method = "submit(Lnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V",
        at = invoke("Lnet/minecraft/client/renderer/SubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;IIILnet/minecraft/client/renderer/texture/UvMapping;I)V")
    )]
    #[allow(clippy::too_many_arguments)]
    fn tint_revealed(
        env: &mut Env,
        collector: SubmitNodeCollector,
        model: Model,
        model_state: JObject,
        pose: PoseStack,
        render_type: RenderType,
        light: i32,
        overlay: i32,
        tint: i32,
        uv_mapping: UvMapping,
        outline_color: i32,
        original: Operation<()>,
        #[local(args_only)] state: LivingEntityRenderState,
    ) -> Result<()> {
        let state = AsRef::<EntityRenderState>::as_ref(&state);
        let tint = true_sight::tint(env, state, |module| module.entity_color)?.unwrap_or(tint);
        original.call(
            env,
            (
                collector,
                model,
                model_state,
                pose,
                render_type,
                light,
                overlay,
                tint,
                uv_mapping,
                outline_color,
            ),
        )?;
        Ok(())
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
