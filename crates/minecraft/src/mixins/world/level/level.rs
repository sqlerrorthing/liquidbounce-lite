use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::level::Level;
use client::world::simulation;

#[mixin(target = Level)]
pub struct LevelMixin;

#[mixin_impl]
impl LevelMixin {
    /// A pressure plate goes down for a player that is on it, but not for a copy of one.
    #[inject(
        method = "setBlock(Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;II)Z",
        at = head,
        cancellable
    )]
    fn keep_block(env: &mut Env, ci: &CallbackInfoReturnable<bool>) -> Result<()> {
        if simulation::is_ticking() {
            ci.set_return_value(env, false)?;
        }
        Ok(())
    }
}
