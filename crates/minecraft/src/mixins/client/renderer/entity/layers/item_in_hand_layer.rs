use patchit::prelude::*;
use patchit::{Env, Result};

use crate::chams;
use crate::net::minecraft::client::renderer::entity::layers::ItemInHandLayer;
use crate::net::minecraft::client::renderer::entity::state::{
    ArmedEntityRenderState, EntityRenderState,
};

#[mixin(target = ItemInHandLayer)]
pub struct ItemInHandLayerMixin;

#[mixin_impl]
impl ItemInHandLayerMixin {
    #[inject(
        method = "submitArmWithItem",
        at = invoke("Lnet/minecraft/client/renderer/item/ItemStackRenderState;submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;III)V")
    )]
    fn track_item(env: &mut Env, #[local(args_only)] state: ArmedEntityRenderState) -> Result<()> {
        chams::track_held_item(env, AsRef::<EntityRenderState>::as_ref(&state))
    }

    #[inject(
        method = "submitArmWithItem",
        at = invoke("Lnet/minecraft/client/renderer/item/ItemStackRenderState;submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;III)V", shift = after)
    )]
    fn end_item() {
        chams::end_held_item();
    }
}
