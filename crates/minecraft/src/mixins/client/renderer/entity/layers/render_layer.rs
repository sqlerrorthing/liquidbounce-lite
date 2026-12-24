use patchit::prelude::*;
use patchit::{Env, Result};

use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::net::minecraft::client::model::Model;
use crate::net::minecraft::client::renderer::OrderedSubmitNodeCollector;
use crate::net::minecraft::client::renderer::entity::layers::RenderLayer;
use crate::net::minecraft::client::renderer::entity::state::{
    EntityRenderState, LivingEntityRenderState,
};
use crate::net::minecraft::client::renderer::rendertype::{RenderType, RenderTypes};
use crate::net::minecraft::client::renderer::texture::UvMapping;
use crate::net::minecraft::resources::Identifier;
use crate::true_sight;

#[mixin(target = RenderLayer)]
pub struct RenderLayerMixin;

#[mixin_impl]
impl RenderLayerMixin {
    /// The type that layers use otherwise does not blend: the tint would not show through.
    #[wrap_operation(
        method = "renderColoredCutoutModel",
        at = invoke("Lnet/minecraft/client/renderer/rendertype/RenderTypes;entityCutout(Lnet/minecraft/resources/Identifier;)Lnet/minecraft/client/renderer/rendertype/RenderType;")
    )]
    fn blend_revealed<'env>(
        env: &mut Env<'env>,
        texture: Identifier<'env>,
        original: Operation<'env, RenderType<'env>>,
        #[local(args_only)] state: LivingEntityRenderState<'env>,
    ) -> Result<RenderType<'env>> {
        if true_sight::shows(env, AsRef::<EntityRenderState>::as_ref(&state))? {
            return Ok(RenderTypes::entity_translucent_cull(env, &texture)?);
        }
        Ok(original.call(env, (texture,))?)
    }

    #[wrap_operation(
        method = "renderColoredCutoutModel",
        at = invoke("Lnet/minecraft/client/renderer/OrderedSubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;IIILnet/minecraft/client/renderer/texture/UvMapping;I)V")
    )]
    #[allow(clippy::too_many_arguments)]
    fn tint_revealed(
        env: &mut Env,
        collector: OrderedSubmitNodeCollector,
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
        let tint = true_sight::tint(env, state, |module| module.entity_feature_layer_color)?
            .unwrap_or(tint);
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
