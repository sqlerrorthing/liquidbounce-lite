use client::Client;
use client::modules::render::{AntiBlind, DoRender};
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::renderer::ScreenEffectRenderer;

#[mixin(target = ScreenEffectRenderer)]
pub struct ScreenEffectRendererMixin;

#[mixin_impl]
impl ScreenEffectRendererMixin {
    #[inject(method = "submitBlockSprite", at = head, cancellable)]
    fn hide_wall(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::WallOverlay)
    }

    /// The color of the fire: white, and almost opaque.
    #[modify_constant(method = "buildFireQuad", constant = int(-436_207_617))]
    fn fire_color(original: i32) -> i32 {
        let mut opacity = 100;
        Client::get()
            .modules()
            .is_running_and(|anti_blind: &AntiBlind| {
                opacity = anti_blind.fire_opacity;
                true
            });
        let color = original.cast_unsigned();
        let alpha = (color >> 24) * opacity / 100;
        ((alpha << 24) | (color & 0x00FF_FFFF)).cast_signed()
    }
}
