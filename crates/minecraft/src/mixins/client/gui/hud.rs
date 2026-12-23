use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::DeltaTracker;
use crate::net::minecraft::client::gui::{GuiGraphicsExtractor, Hud};

#[mixin(target = Hud)]
pub struct HudMixin;

#[mixin_impl]
impl HudMixin {
    /// Over the HUD, but below a screen that was opened in the meantime.
    #[inject(
        method = "extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/client/DeltaTracker;)V",
        at = tail
    )]
    fn draw_closing_click_gui(
        env: &mut Env,
        graphics: GuiGraphicsExtractor,
        _delta: DeltaTracker,
    ) -> Result<()> {
        click_gui::with(|overlay| overlay.draw_closing(env, &graphics))
    }
}
