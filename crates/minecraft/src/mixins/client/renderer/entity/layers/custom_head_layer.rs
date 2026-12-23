use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::entity::layers::CustomHeadLayer;
use crate::net::minecraft::client::renderer::entity::state::{
    AvatarRenderState, LivingEntityRenderState,
};

#[mixin(target = CustomHeadLayer)]
pub struct CustomHeadLayerMixin;

#[mixin_impl]
impl CustomHeadLayerMixin {
    #[inject(
        method = "submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;ILnet/minecraft/client/renderer/entity/state/LivingEntityRenderState;FF)V",
        at = head,
        cancellable
    )]
    fn hide_head(
        env: &mut Env,
        #[local(args_only)] state: LivingEntityRenderState,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if hides(DoRender::Armor) && env.cast_local::<AvatarRenderState>(state).is_ok() {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
