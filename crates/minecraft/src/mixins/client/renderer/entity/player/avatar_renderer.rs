use patchit::Result;
use patchit::prelude::*;

use crate::auto_blocking;
use crate::net::minecraft::client::model::HumanoidModel_ArmPose;
use crate::net::minecraft::client::renderer::entity::player::AvatarRenderer;
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::entity::Avatar;
use crate::net::minecraft::world::item::ItemStack;
use crate::player::is_local_player;

#[mixin(target = AvatarRenderer)]
pub struct AvatarRendererMixin;

#[mixin_impl]
impl AvatarRendererMixin {
    #[inject(
        method = "getArmPose(Lnet/minecraft/world/entity/Avatar;Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/client/model/HumanoidModel$ArmPose;",
        at = head,
        cancellable
    )]
    fn show_blocking<'env>(
        env: &mut Env<'env>,
        avatar: Avatar,
        item: ItemStack,
        hand: InteractionHand,
        ci: &CallbackInfoReturnable<'env, HumanoidModel_ArmPose<'env>>,
    ) -> Result<()> {
        if auto_blocking::poses(env, &item, &hand)? && is_local_player(env, &avatar)? {
            let pose = HumanoidModel_ArmPose::block(env)?;
            ci.set_return_value(env, pose)?;
        }
        Ok(())
    }
}
