use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::phys::Vec3;
use client::world::simulation;

/// The class is not the game's: [`simulation`] makes it, and this moves it like the local
/// player.
#[mixin(target = "liquidbounce/SimulatedPlayer", view = Player)]
pub struct SimulatedPlayerMixin;

#[mixin_impl]
impl SimulatedPlayerMixin {
    #[inject(method = "aiStep", at = head)]
    fn before_step(&self, env: &mut Env) -> Result<()> {
        simulation::before_step(env, self)
    }

    #[inject(method = "aiStep", at = return)]
    fn after_step(&self, env: &mut Env) -> Result<()> {
        simulation::after_step(env, self)
    }

    #[inject(method = "applyInput", at = head)]
    fn apply_input(&self, env: &mut Env) -> Result<()> {
        simulation::apply_input(env, self)
    }

    #[inject(method = "isHorizontalCollisionMinor", at = head, cancellable)]
    fn is_collision_minor(
        &self,
        env: &mut Env,
        movement: Vec3,
        ci: &CallbackInfoReturnable<bool>,
    ) -> Result<()> {
        let is_minor = simulation::is_collision_minor(env, self, &movement)?;
        ci.set_return_value(env, is_minor)?;
        Ok(())
    }
}
