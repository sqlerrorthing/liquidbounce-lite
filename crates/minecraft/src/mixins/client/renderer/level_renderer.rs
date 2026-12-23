use client::modules::render::DoRender;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::java::JavaList;
use crate::net::minecraft::client::renderer::SubmitNodeCollector;

// By name: the bindings leave out lambdas, so a target with bindings has no such method.
#[mixin(target = "net/minecraft/client/renderer/LevelRenderer")]
pub struct LevelRendererMixin;

#[mixin_impl]
impl LevelRendererMixin {
    #[wrap_with_condition(
        method = "submitBlockDestroyAnimation",
        at = invoke("Lnet/minecraft/client/renderer/SubmitNodeCollector;submitBreakingBlockModel(Lcom/mojang/blaze3d/vertex/PoseStack;Ljava/util/List;IZ)V")
    )]
    fn show_block_breaking(
        _collector: SubmitNodeCollector,
        _pose: PoseStack,
        _parts: JavaList,
        _progress: i32,
        _translucent: bool,
    ) -> bool {
        !hides(DoRender::BlockBreakOverlay)
    }
}
