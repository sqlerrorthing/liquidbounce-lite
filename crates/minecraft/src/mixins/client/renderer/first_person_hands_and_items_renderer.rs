use client::item::Hand;
use patchit::Result;
use patchit::prelude::*;

use crate::auto_blocking;
use crate::net::minecraft::client::renderer::FirstPersonHandsAndItemsRenderer;
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::item::ItemStack;
use crate::world::interaction_hand;

/// As long as a shield lasts: an item that is shown as if it blocked has not been used for
/// any time.
const USE_TICKS: i32 = 72_000;

#[mixin(target = FirstPersonHandsAndItemsRenderer)]
pub struct FirstPersonHandsAndItemsRendererMixin;

/// The first use of each field is about crossbows.
#[mixin_impl]
impl FirstPersonHandsAndItemsRendererMixin {
    #[modify_expression_value(
        method = "submitArmWithItem",
        at = field("Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;isUsingItem:Z", get, ordinal = 1)
    )]
    fn is_using_item(
        env: &mut Env,
        original: bool,
        #[local(args_only)] hand: InteractionHand,
        #[local(args_only)] item: ItemStack,
    ) -> Result<bool> {
        Ok(original || auto_blocking::poses(env, &item, &hand)?)
    }

    #[modify_expression_value(
        method = "submitArmWithItem",
        at = field("Lnet/minecraft/client/renderer/entity/state/AvatarRenderState;useItemHand:Lnet/minecraft/world/InteractionHand;", get, ordinal = 1)
    )]
    fn used_hand<'env>(
        env: &mut Env<'env>,
        original: InteractionHand<'env>,
        #[local(args_only)] hand: InteractionHand<'env>,
        #[local(args_only)] item: ItemStack<'env>,
    ) -> Result<InteractionHand<'env>> {
        if auto_blocking::poses(env, &item, &hand)? {
            interaction_hand(env, Hand::Main)
        } else {
            Ok(original)
        }
    }

    /// The second one too.
    #[modify_expression_value(
        method = "submitArmWithItem",
        at = field("Lnet/minecraft/client/renderer/state/level/FirstPersonHandsAndItemsRenderState;useItemRemainingTicks:I", get, ordinal = 2)
    )]
    fn use_ticks_left(
        env: &mut Env,
        original: i32,
        #[local(args_only)] hand: InteractionHand,
        #[local(args_only)] item: ItemStack,
    ) -> Result<i32> {
        Ok(if auto_blocking::poses(env, &item, &hand)? {
            USE_TICKS
        } else {
            original
        })
    }
}
