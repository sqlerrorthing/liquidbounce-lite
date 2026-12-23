use client::modules::render::DoRender;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::chams;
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

    #[inject(
        method = "render",
        at = invoke("Lnet/minecraft/client/renderer/LevelRenderer;submitFeatures(Lnet/minecraft/client/renderer/state/level/LevelRenderState;Lnet/minecraft/client/renderer/SubmitNodeCollector;Z)V")
    )]
    fn begin_chams(env: &mut Env) {
        chams::begin_frame(env);
    }

    #[inject(
        method = "render",
        at = invoke("Lnet/minecraft/client/renderer/LevelRenderer;submitFeatures(Lnet/minecraft/client/renderer/state/level/LevelRenderState;Lnet/minecraft/client/renderer/SubmitNodeCollector;Z)V", shift = after)
    )]
    fn end_chams_capture() {
        chams::end_capture();
    }

    /// In the pass that draws the world, once the light for it is set.
    #[inject(
        method = "lambda$addMainPass$0",
        at = invoke("Lcom/mojang/blaze3d/platform/Lighting;setupFor(Lcom/mojang/blaze3d/platform/Lighting$Entry;)V", shift = after)
    )]
    fn draw_chams(env: &mut Env) {
        chams::draw(env);
    }

    #[inject(
        method = "render",
        at = invoke("Lcom/mojang/blaze3d/framegraph/FrameGraphBuilder;execute(Lcom/mojang/blaze3d/resource/GraphicsResourceAllocator;Lcom/mojang/blaze3d/framegraph/FrameGraphBuilder$Inspector;)V", shift = after)
    )]
    fn show_chams(env: &mut Env) {
        chams::show(env);
    }
}
