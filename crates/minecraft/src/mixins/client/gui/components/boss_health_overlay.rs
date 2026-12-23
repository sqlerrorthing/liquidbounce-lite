use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::gui::components::BossHealthOverlay;

#[mixin(target = BossHealthOverlay)]
pub struct BossHealthOverlayMixin;

#[mixin_impl]
impl BossHealthOverlayMixin {
    #[inject(method = "extractRenderState", at = head, cancellable)]
    fn hide_boss_bars(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::BossBars)
    }
}
