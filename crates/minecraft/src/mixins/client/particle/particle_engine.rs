use client::Client;
use client::modules::render::AntiBlind;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::particle::ParticleEngine;

#[mixin(target = ParticleEngine)]
pub struct ParticleEngineMixin;

#[mixin_impl]
impl ParticleEngineMixin {
    #[inject(method = "add", at = head, cancellable)]
    fn hide_particle(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        if Client::get()
            .modules()
            .is_running_and(|anti_blind: &AntiBlind| anti_blind.no_particles)
        {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
