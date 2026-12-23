use client::Client;
use client::modules::render::FreeCam;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::gui::{GuiGraphicsExtractor, Hud};
use crate::net::minecraft::client::{CameraType, DeltaTracker};
use crate::{camera, click_gui};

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

    /// There is nothing to aim at with a free camera that does not interact.
    #[inject(method = "extractCrosshair", at = head, cancellable)]
    fn hide_crosshair(
        env: &mut Env,
        _graphics: GuiGraphicsExtractor,
        _delta: DeltaTracker,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        let hides = Client::get()
            .modules()
            .is_running_and(|free_cam: &FreeCam| {
                free_cam.camera().is_some() && !free_cam.interacts()
            });
        if hides {
            ci.cancel(env)?;
        }
        Ok(())
    }

    #[modify_expression_value(
        method = ["extractCrosshair", "extractCameraOverlays"],
        at = invoke("Lnet/minecraft/client/Options;getCameraType()Lnet/minecraft/client/CameraType;")
    )]
    fn perspective<'env>(
        env: &mut Env<'env>,
        original: CameraType<'env>,
    ) -> Result<CameraType<'env>> {
        camera::perspective(env, original)
    }
}
