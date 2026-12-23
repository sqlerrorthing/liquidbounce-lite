use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::clear_fog;
use crate::net::minecraft::client::renderer::fog::FogData;
use crate::net::minecraft::client::renderer::fog::environment::WaterFogEnvironment;

#[mixin(target = WaterFogEnvironment)]
pub struct WaterFogEnvironmentMixin;

#[mixin_impl]
impl WaterFogEnvironmentMixin {
    #[inject(method = "setupFog", at = tail)]
    fn clear(env: &mut Env, #[local(args_only)] fog: FogData) -> Result<()> {
        clear_fog(env, &fog, DoRender::LiquidsFog)
    }
}
