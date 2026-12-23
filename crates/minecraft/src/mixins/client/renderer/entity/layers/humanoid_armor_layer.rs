use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::entity::layers::HumanoidArmorLayer;
use crate::net::minecraft::client::renderer::entity::state::{
    AvatarRenderState, HumanoidRenderState,
};

#[mixin(target = HumanoidArmorLayer)]
pub struct HumanoidArmorLayerMixin;

#[mixin_impl]
impl HumanoidArmorLayerMixin {
    #[inject(method = "renderArmorPiece", at = head, cancellable)]
    fn hide_armor(
        env: &mut Env,
        #[local(args_only)] state: HumanoidRenderState,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if hides(DoRender::Armor) && env.cast_local::<AvatarRenderState>(state).is_ok() {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
