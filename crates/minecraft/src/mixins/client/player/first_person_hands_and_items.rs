use patchit::Result;
use patchit::prelude::*;
use client::modules::render::silent_hotbar::SilentHotbar as ModuleSilentHotbar;
use client::Client;
use macros::java;
use crate::java::JavaList;
use crate::net::minecraft::client::player::{FirstPersonHandsAndItems, LocalPlayer};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::item::ItemStack;

#[mixin(target = FirstPersonHandsAndItems)]
pub struct FirstPersonHandsAndItemsMixin;

#[mixin_impl]
impl FirstPersonHandsAndItemsMixin {
    #[modify_expression_value(
        method = "tick",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getMainHandItem()Lnet/minecraft/world/item/ItemStack;")
    )]
    fn inject_silent_hotbar<'env>(
        env: &mut Env<'env>,
        original: ItemStack<'env>,
        #[local(args_only)] player: LocalPlayer<'env>,
    ) -> Result<ItemStack<'env>> {
        Ok(if let Some(slot) = Client::get().hotbar().slot() && Client::get().modules().is_running::<ModuleSilentHotbar>() {
            java!(env,
                player.to::<Player>()
                    .get_inventory()
                    .get_non_equipment_items().to::<JavaList>()
                    .get(slot as jint).to::<ItemStack>()
            )
        } else {
            original
        })
    }

    #[modify_expression_value(
        method = "tick",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;getItemSwapScale(F)F")
    )]
    fn inject_silent_hotbar_no_cooldown(
        original: f32
    ) -> Result<f32> {
        Ok(if Client::get().modules().is_running_and(|m: &ModuleSilentHotbar| m.no_cooldown_progress) && Client::get().hotbar().slot().is_some() {
            1.0
        } else {
            original
        })
    }
}
