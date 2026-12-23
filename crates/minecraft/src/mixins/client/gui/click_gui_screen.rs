use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::gui::screens::Screen;

/// The class is not the game's: [`click_gui`] makes it.
#[mixin(target = "liquidbounce/ClickGuiScreen", view = Screen)]
pub struct ClickGuiScreenMixin;

#[mixin_impl]
impl ClickGuiScreenMixin {
    /// In place of the game's dark background.
    #[inject(method = "extractBackground(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V", at = head)]
    fn background(
        &self,
        env: &mut Env,
        graphics: GuiGraphicsExtractor,
        _mouse_x: i32,
        _mouse_y: i32,
        _partial_tick: f32,
    ) -> Result<()> {
        click_gui::with(|overlay| {
            if overlay.blurs() {
                self.extract_blurred_background(env, &graphics)?;
            }
            Ok(())
        })
    }

    #[inject(method = "extractRenderState(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V", at = head)]
    fn draw(
        env: &mut Env,
        graphics: GuiGraphicsExtractor,
        _mouse_x: i32,
        _mouse_y: i32,
        _partial_tick: f32,
    ) -> Result<()> {
        click_gui::with(|overlay| overlay.draw(env, &graphics))
    }
}
