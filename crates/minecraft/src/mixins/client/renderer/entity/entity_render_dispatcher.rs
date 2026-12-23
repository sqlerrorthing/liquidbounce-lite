use patchit::prelude::*;

use crate::chams;
use crate::net::minecraft::client::renderer::entity::EntityRenderDispatcher;

#[mixin(target = EntityRenderDispatcher)]
pub struct EntityRenderDispatcherMixin;

#[mixin_impl]
impl EntityRenderDispatcherMixin {
    #[inject(
        method = "submit(Lnet/minecraft/client/renderer/entity/state/EntityRenderState;Lnet/minecraft/client/renderer/state/level/CameraRenderState;DDDLcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;)V",
        at = head
    )]
    fn before_entity() {
        chams::end_entity();
    }

    #[inject(
        method = "submit(Lnet/minecraft/client/renderer/entity/state/EntityRenderState;Lnet/minecraft/client/renderer/state/level/CameraRenderState;DDDLcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;)V",
        at = return
    )]
    fn after_entity() {
        chams::end_entity();
    }
}
