use client::modules::movement::PushBy;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::{Entity, EntityFluidInteraction};
use crate::net::minecraft::world::phys::Vec3;
use crate::player::{is_local_player, prevents_push};

#[mixin(target = EntityFluidInteraction)]
pub struct EntityFluidInteractionMixin;

#[mixin_impl]
impl EntityFluidInteractionMixin {
    /// Where a liquid flows to, and takes the player along.
    #[modify_expression_value(
        method = "update",
        at = invoke("Lnet/minecraft/world/level/material/FluidState;getFlow(Lnet/minecraft/world/level/BlockGetter;Lnet/minecraft/core/BlockPos;)Lnet/minecraft/world/phys/Vec3;")
    )]
    fn flow<'env>(
        env: &mut Env<'env>,
        original: Vec3<'env>,
        entity: Entity<'env>,
        _ignores_current: bool,
    ) -> Result<Vec3<'env>> {
        if prevents_push(PushBy::Liquids) && is_local_player(env, &entity)? {
            return Ok(Vec3::zero(env)?);
        }
        Ok(original)
    }
}
