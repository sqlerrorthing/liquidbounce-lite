use patchit::prelude::*;
use patchit::{Env, Result};

use crate::chams;
use crate::net::minecraft::client::renderer::entity::layers::CapeLayer;
use crate::net::minecraft::client::renderer::entity::state::{
    AvatarRenderState, EntityRenderState,
};
use crate::net::minecraft::client::renderer::rendertype::RenderType;

#[mixin(target = CapeLayer)]
pub struct CapeLayerMixin;

#[mixin_impl]
impl CapeLayerMixin {
    #[modify_arg(
        method = "submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/client/renderer/entity/state/AvatarRenderState;FF)V",
        at = invoke("Lnet/minecraft/client/renderer/SubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;III)V"),
        index = 3
    )]
    fn track_cape(
        env: &mut Env,
        render_type: RenderType,
        #[local(args_only)] state: AvatarRenderState,
    ) -> Result<RenderType> {
        chams::track_model(
            env,
            AsRef::<EntityRenderState>::as_ref(&state),
            &render_type,
        )?;
        Ok(render_type)
    }
}
