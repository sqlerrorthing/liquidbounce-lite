use client::Client;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::item::Item;
use crate::net::minecraft::world::level::{ClipContext_Fluid, Level};
use crate::net::minecraft::world::phys::Vec3;
use crate::player::{is_local_player, view_vector};

#[mixin(target = Item)]
pub struct ItemMixin;

#[mixin_impl]
impl ItemMixin {
    /// Buckets, boats, ... find the block they are used on by themselves.
    #[modify_expression_value(
        method = "getPlayerPOVHitResult",
        at = invoke("Lnet/minecraft/world/entity/player/Player;calculateViewVector(FF)Lnet/minecraft/world/phys/Vec3;")
    )]
    fn aim<'env>(
        env: &mut Env<'env>,
        original: Vec3<'env>,
        _level: Level<'env>,
        player: Player<'env>,
        _fluid: ClipContext_Fluid<'env>,
    ) -> Result<Vec3<'env>> {
        match Client::get().rotations().current() {
            Some(rotation) if is_local_player(env, &player)? => view_vector(env, rotation),
            _ => Ok(original),
        }
    }
}
