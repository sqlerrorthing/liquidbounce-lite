use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::player::Inventory;
use crate::player::{is_local_player, silent_slot};

#[mixin(target = Inventory)]
pub struct InventoryMixin;

#[mixin_impl]
impl InventoryMixin {
    /// The slot of the item in the main hand. The hotbar on the screen does not ask here.
    #[modify_expression_value(
        method = ["removeFromSelected", "tick", "getSelectedItem", "setSelectedItem"],
        at = field("Lnet/minecraft/world/entity/player/Inventory;selected:I", get)
    )]
    fn used_slot(&self, env: &mut Env, original: i32) -> Result<i32> {
        let Some(slot) = silent_slot() else {
            return Ok(original);
        };
        let owner = self.player(env)?;
        Ok(if is_local_player(env, &owner)? {
            slot
        } else {
            original
        })
    }
}
