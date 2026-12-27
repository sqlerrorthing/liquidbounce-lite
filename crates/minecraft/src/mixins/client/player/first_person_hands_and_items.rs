use client::Client;
use client::modules::render::silent_hotbar::SilentHotbar;
use patchit::Result;
use patchit::prelude::*;

use crate::java::java;
use crate::net::minecraft::client::player::{FirstPersonHandsAndItems, LocalPlayer};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::item::ItemStack;
use crate::player::silent_slot;

#[mixin(target = FirstPersonHandsAndItems)]
pub struct FirstPersonHandsAndItemsMixin;

#[mixin_impl]
impl FirstPersonHandsAndItemsMixin {
    /// The hand holds the item the user selected, not the one used for the server, which
    /// `original` is while a module uses another slot.
    #[modify_expression_value(
        method = "tick",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getMainHandItem()Lnet/minecraft/world/item/ItemStack;")
    )]
    fn visible_item<'env>(
        env: &mut Env<'env>,
        original: ItemStack<'env>,
        #[local(args_only)] player: LocalPlayer<'env>,
    ) -> Result<ItemStack<'env>> {
        if silent_slot().is_none() || !Client::get().modules().is_running::<SilentHotbar>() {
            return Ok(original);
        }
        let inventory = java!(env, player.to::<Player>().get_inventory());
        // Not changed by the silent slot, unlike the selected item.
        let slot = inventory.get_selected_slot(env)?;
        Ok(inventory.get_item(env, slot)?)
    }

    /// The hand does not go down for the cooldown that a change of the slot starts.
    #[modify_expression_value(
        method = "tick",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getItemSwapScale(F)F")
    )]
    fn swap_scale(original: f32) -> f32 {
        let hides_cooldown = silent_slot().is_some()
            && Client::get()
                .modules()
                .is_running_and(|module: &SilentHotbar| module.no_cooldown_progress);
        if hides_cooldown { 1.0 } else { original }
    }
}
