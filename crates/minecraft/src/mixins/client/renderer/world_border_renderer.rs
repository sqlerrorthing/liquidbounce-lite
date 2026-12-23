use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::renderer::WorldBorderRenderer;

#[mixin(target = WorldBorderRenderer)]
pub struct WorldBorderRendererMixin;

#[mixin_impl]
impl WorldBorderRendererMixin {
    #[inject(method = "render", at = head, cancellable)]
    fn hide_world_border(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::WorldBorder)
    }
}
