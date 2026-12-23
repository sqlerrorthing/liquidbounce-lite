use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::clear_fog;
use crate::net::minecraft::client::renderer::fog::FogData;
use crate::net::minecraft::client::renderer::fog::environment::PowderedSnowFogEnvironment;

#[mixin(target = PowderedSnowFogEnvironment)]
pub struct PowderedSnowFogEnvironmentMixin;

#[mixin_impl]
impl PowderedSnowFogEnvironmentMixin {
    #[inject(method = "setupFog", at = tail)]
    fn clear(env: &mut Env, #[local(args_only)] fog: FogData) -> Result<()> {
        clear_fog(env, &fog, DoRender::PowderSnowFog)
    }
}
