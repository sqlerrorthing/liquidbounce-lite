use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::fog::environment::MobEffectFogEnvironment;
use crate::net::minecraft::world::effect::MobEffects;

#[mixin(target = MobEffectFogEnvironment)]
pub struct MobEffectFogEnvironmentMixin;

#[mixin_impl]
impl MobEffectFogEnvironmentMixin {
    #[modify_return_value(method = "isApplicable")]
    fn show(&self, env: &mut Env, original: bool) -> Result<bool> {
        if !original {
            return Ok(false);
        }
        let effect = self.get_mob_effect(env)?;
        let effects = [
            (MobEffects::blindness(env)?, DoRender::Blinding),
            (MobEffects::darkness(env)?, DoRender::Darkness),
        ];
        for (known, what) in effects {
            if env.is_same_object(&effect, &known)? {
                return Ok(!hides(what));
            }
        }
        Ok(true)
    }
}
