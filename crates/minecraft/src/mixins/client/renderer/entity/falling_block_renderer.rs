use client::modules::render::DoRender;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::entity::FallingBlockRenderer;

#[mixin(target = FallingBlockRenderer)]
pub struct FallingBlockRendererMixin;

#[mixin_impl]
impl FallingBlockRendererMixin {
    #[modify_return_value(
        method = "shouldRender(Lnet/minecraft/world/entity/item/FallingBlockEntity;Lnet/minecraft/client/renderer/culling/Frustum;DDDF)Z"
    )]
    fn show(original: bool) -> bool {
        original && !hides(DoRender::FallingBlocks)
    }
}
