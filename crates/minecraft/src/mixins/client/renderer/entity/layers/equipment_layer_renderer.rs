use patchit::prelude::*;
use patchit::{Env, Result};

use crate::chams;
use crate::net::minecraft::client::renderer::entity::layers::EquipmentLayerRenderer;
use crate::net::minecraft::client::renderer::entity::state::{
    EntityRenderState, LivingEntityRenderState,
};
use crate::net::minecraft::client::renderer::rendertype::RenderType;

#[mixin(target = EquipmentLayerRenderer)]
pub struct EquipmentLayerRendererMixin;

#[mixin_impl]
impl EquipmentLayerRendererMixin {
    #[modify_arg(
        method = "renderLayers(Lnet/minecraft/client/resources/model/EquipmentClientInfo$LayerType;Lnet/minecraft/resources/ResourceKey;Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lnet/minecraft/world/item/ItemStack;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/resources/Identifier;II)V",
        at = invoke("Lnet/minecraft/client/renderer/OrderedSubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;IIILnet/minecraft/client/renderer/texture/UvMapping;I)V"),
        index = 3
    )]
    fn track_equipment(
        env: &mut Env,
        render_type: RenderType,
        #[local(args_only)] state: JObject,
    ) -> Result<RenderType> {
        // Blocks do not wear anything, but the game does not promise that.
        if let Ok(state) = env.as_cast::<LivingEntityRenderState>(&state) {
            let state = env.new_local_ref(&*state)?;
            chams::track_model(
                env,
                AsRef::<EntityRenderState>::as_ref(&state),
                &render_type,
            )?;
        }
        Ok(render_type)
    }
}
