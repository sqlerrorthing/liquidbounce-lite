use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::world::level::block::FallingParticlesLeavesBlock;

#[mixin(target = FallingParticlesLeavesBlock)]
pub struct FallingParticlesLeavesBlockMixin;

#[mixin_impl]
impl FallingParticlesLeavesBlockMixin {
    #[inject(method = "makeFallingLeavesParticles", at = head, cancellable)]
    fn hide_falling_leaves(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::FallingLeaves)
    }
}
