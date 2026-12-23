use patchit::prelude::*;
use patchit::{Env, Result};

use crate::chams::{self, ItemCall, ModelCall};
use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::net::minecraft::client::model::Model;
use crate::net::minecraft::client::renderer::SubmitNodeCollection;
use crate::net::minecraft::client::renderer::item::ItemStackRenderState_FoilType;
use crate::net::minecraft::client::renderer::rendertype::RenderType;
use crate::net::minecraft::client::renderer::texture::UvMapping;
use crate::net::minecraft::client::resources::model::geometry::ItemQuads;
use crate::net::minecraft::world::item::ItemDisplayContext;

#[mixin(target = SubmitNodeCollection)]
pub struct SubmitNodeCollectionMixin;

#[mixin_impl]
impl SubmitNodeCollectionMixin {
    /// Of a captured model, the game only draws the outline, like of an outline.
    #[modify_expression_value(
        method = "submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;IIILnet/minecraft/client/renderer/texture/UvMapping;I)V",
        at = invoke("Lnet/minecraft/client/renderer/rendertype/RenderType;isOutline()Z")
    )]
    #[allow(clippy::too_many_arguments)]
    fn capture_model(
        env: &mut Env,
        original: bool,
        model: Model,
        state: JObject,
        pose: PoseStack,
        render_type: RenderType,
        light: i32,
        overlay: i32,
        tint: i32,
        uv_mapping: UvMapping,
        _outline_color: i32,
    ) -> Result<bool> {
        let call = ModelCall {
            model: &model,
            state: &state,
            pose: &pose,
            render_type: &render_type,
            light,
            overlay,
            tint,
            uv_mapping: &uv_mapping,
        };
        Ok(original || chams::capture_model(env, &call)?)
    }

    #[inject(method = "submitItem", at = head)]
    #[allow(clippy::too_many_arguments)]
    fn capture_item(
        env: &mut Env,
        pose: PoseStack,
        context: ItemDisplayContext,
        light: i32,
        overlay: i32,
        _outline_color: i32,
        tints: JIntArray,
        quads: ItemQuads,
        foil: ItemStackRenderState_FoilType,
    ) -> Result<()> {
        let call = ItemCall {
            pose: &pose,
            context: &context,
            light,
            overlay,
            tints: &tints,
            quads: &quads,
            foil: &foil,
        };
        chams::capture_item(env, &call)
    }

    /// Of a captured item, the game only draws the outline.
    #[modify_expression_value(
        method = "submitItem",
        at = invoke("Ljava/util/List;isEmpty()Z")
    )]
    fn hide_captured_item(original: bool) -> bool {
        original || chams::is_item_captured()
    }
}
