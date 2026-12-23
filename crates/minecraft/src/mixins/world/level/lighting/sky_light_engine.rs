use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::world::level::lighting::SkyLightEngine;

#[mixin(target = SkyLightEngine)]
pub struct SkyLightEngineMixin;

#[mixin_impl]
impl SkyLightEngineMixin {
    #[inject(method = "propagateIncrease", at = head, cancellable)]
    fn stop_updates(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::SkylightUpdates)
    }
}
