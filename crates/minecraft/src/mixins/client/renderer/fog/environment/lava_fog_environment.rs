use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::clear_fog;
use crate::net::minecraft::client::renderer::fog::FogData;
use crate::net::minecraft::client::renderer::fog::environment::LavaFogEnvironment;

#[mixin(target = LavaFogEnvironment)]
pub struct LavaFogEnvironmentMixin;

#[mixin_impl]
impl LavaFogEnvironmentMixin {
    #[inject(method = "setupFog", at = tail)]
    fn clear(env: &mut Env, #[local(args_only)] fog: FogData) -> Result<()> {
        clear_fog(env, &fog, DoRender::LiquidsFog)
    }
}
