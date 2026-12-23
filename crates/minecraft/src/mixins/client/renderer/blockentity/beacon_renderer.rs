use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::renderer::blockentity::BeaconRenderer;

#[mixin(target = BeaconRenderer)]
pub struct BeaconRendererMixin;

#[mixin_impl]
impl BeaconRendererMixin {
    #[inject(method = "submit(Lnet/minecraft/client/renderer/blockentity/state/BeaconRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V", at = head, cancellable)]
    fn hide_beam(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::BeaconBeams)
    }
}
