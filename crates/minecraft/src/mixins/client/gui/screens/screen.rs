use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::gui::screens::Screen;

#[mixin(target = Screen)]
pub struct ScreenMixin;

#[mixin_impl]
impl ScreenMixin {
    #[inject(method = "extractTransparentBackground", at = head, cancellable)]
    fn hide_background(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::GuiBackground)
    }
}
