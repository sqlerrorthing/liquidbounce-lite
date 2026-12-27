use client::Client;
use client::modules::movement::PushBy;
use client::modules::render::{DoRender, Sight, TrueSight};
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::{cancel_if_hidden, hides};
use crate::java::{JavaList, java};
use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::net::minecraft::core::particles::{ParticleOptions, ParticleTypes};
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::level::block::state::{
    BlockBehaviour_BlockStateBase, BlockState,
};
use crate::net::minecraft::world::level::block::{Block, Blocks};
use crate::net::minecraft::world::phys::AABB;
use crate::player::prevents_push;
use client::world::simulation;

#[mixin(target = ClientLevel)]
pub struct ClientLevelMixin;

#[mixin_impl]
impl ClientLevelMixin {
    /// The game marks a block with a particle if it is the one that a player in creative mode
    /// holds. For a block to show, this says that it is: `held` is null for everyone else.
    #[redirect(
        method = "doAnimateTick",
        at = invoke(
            "Lnet/minecraft/world/level/block/state/BlockState;getBlock()Lnet/minecraft/world/level/block/Block;",
            ordinal = 1
        )
    )]
    fn mark_hidden_block<'env>(
        env: &mut Env<'env>,
        state: BlockState<'env>,
        #[local(args_only)] held: Block<'env>,
    ) -> Result<Block<'env>> {
        let block = java!(env, state.to::<BlockBehaviour_BlockStateBase>().get_block());
        let modules = Client::get().modules();
        let Some(sight) = modules.is_running_with(|module: &TrueSight| module.sight) else {
            return Ok(block);
        };
        let barrier = Blocks::barrier(env)?;
        let light = Blocks::light(env)?;
        let shows = (sight.contains(Sight::Barriers) && env.is_same_object(&block, &barrier)?)
            || (sight.contains(Sight::Lights) && env.is_same_object(&block, &light)?);
        Ok(if shows { held } else { block })
    }

    /// The client only moves its own player: these are the ones it is in the way of.
    #[inject(method = "getPushableEntities", at = head, cancellable)]
    fn pushable_entities<'env>(
        env: &mut Env<'env>,
        _pusher: Entity<'env>,
        _bounds: AABB<'env>,
        ci: &CallbackInfoReturnable<'env, JavaList<'env>>,
    ) -> Result<()> {
        if prevents_push(PushBy::Entities) {
            let none = JavaList::of(env)?;
            ci.set_return_value(env, none)?;
        }
        Ok(())
    }

    #[inject(
        method = "addParticle(Lnet/minecraft/core/particles/ParticleOptions;DDDDDD)V",
        at = head,
        cancellable
    )]
    fn hide_explosion(
        env: &mut Env,
        #[local(args_only)] particle: ParticleOptions,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if !hides(DoRender::ExplosionParticles) {
            return Ok(());
        }
        let kind = particle.get_type(env)?;
        let explosion = ParticleTypes::explosion(env)?;
        let emitter = ParticleTypes::explosion_emitter(env)?;
        if env.is_same_object(&kind, &explosion)? || env.is_same_object(&kind, &emitter)? {
            ci.cancel(env)?;
        }
        Ok(())
    }

    /// A copy of a player must not splash into the water, ...
    #[inject(method = "doAddParticle", at = head, cancellable)]
    fn hide_simulated(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        if simulation::is_ticking() {
            ci.cancel(env)?;
        }
        Ok(())
    }

    /// The pieces of blocks that an explosion destroys.
    #[inject(method = "trackExplosionEffects", at = head, cancellable)]
    fn hide_exploded_blocks(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::BlockBreakParticles)
    }

    #[inject(method = "addDestroyBlockEffect", at = head, cancellable)]
    fn hide_broken_block(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::BlockBreakParticles)
    }
}
