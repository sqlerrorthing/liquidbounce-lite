use client::Client;
use client::hud::Elements;
use client::modules::render::{DoRender, FreeCam};
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::cancel_if_hidden;
use crate::net::minecraft::client::gui::{GuiGraphicsExtractor, Hud, Hud_ContextualInfo};
use crate::net::minecraft::client::{CameraType, DeltaTracker};
use crate::net::minecraft::resources::Identifier;
use crate::net::minecraft::world::entity::LivingEntity;
use crate::net::minecraft::world::item::component::AttackRange;
use crate::net::minecraft::world::phys::Vec3;
use crate::{camera, click_gui, hud, reach, shapes};

fn cancel_if_replaced(
    env: &mut Env,
    ci: &mut CallbackInfo,
    by: impl FnOnce(&Elements) -> bool,
) -> Result<()> {
    if hud::replaces(by) {
        ci.cancel(env)?;
    }
    Ok(())
}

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

    #[inject(method = "extractHotbarAndDecorations", at = head)]
    fn draw_shapes(
        env: &mut Env,
        graphics: GuiGraphicsExtractor,
        _delta: DeltaTracker,
    ) -> Result<()> {
        shapes::collect_overlay(env, &graphics)
    }

    /// Below the chat and the list of players.
    #[inject(method = "extractHotbarAndDecorations", at = head)]
    fn draw_hud(env: &mut Env, graphics: GuiGraphicsExtractor, _delta: DeltaTracker) -> Result<()> {
        click_gui::with(|overlay| overlay.draw_hud(env, &graphics))
    }

    #[inject(method = "extractScoreboardSidebar", at = head, cancellable)]
    fn replace_scoreboard(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_replaced(env, ci, |elements| elements.scoreboard.enabled)
    }

    #[inject(method = "extractEffects", at = head, cancellable)]
    fn replace_effects(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_replaced(env, ci, |elements| elements.effects.enabled)
    }

    #[inject(
        method = ["extractItemHotbar", "extractPlayerHealth", "extractSelectedItemName", "extractOverlayMessage"],
        at = head,
        cancellable
    )]
    fn replace_hotbar(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_replaced(env, ci, |elements| elements.hotbar.enabled)
    }

    /// The bar above the hotbar.
    #[modify_return_value(method = "nextContextualInfoState", at = return)]
    fn replace_experience<'env>(
        env: &mut Env<'env>,
        original: Hud_ContextualInfo<'env>,
    ) -> Result<Hud_ContextualInfo<'env>> {
        if !hud::replaces(|elements| elements.hotbar.enabled) {
            return Ok(original);
        }
        let experience = Hud_ContextualInfo::experience(env)?;
        if env.is_same_object(&original, &experience)? {
            return Ok(Hud_ContextualInfo::empty(env)?);
        }
        Ok(original)
    }

    /// And the level.
    #[modify_expression_value(
        method = "extractHotbarAndDecorations",
        at = invoke("Lnet/minecraft/client/multiplayer/MultiPlayerGameMode;hasExperience()Z")
    )]
    fn replace_level(original: bool) -> bool {
        original && !hud::replaces(|elements| elements.hotbar.enabled)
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

    /// Whether the crosshair shows that a weapon with a range of its own hits.
    #[modify_receiver(
        method = "extractCrosshair",
        at = invoke("Lnet/minecraft/world/item/component/AttackRange;isInRange(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/phys/Vec3;)Z")
    )]
    fn attack_range<'env>(
        env: &mut Env<'env>,
        range: AttackRange<'env>,
        _attacker: LivingEntity<'env>,
        _at: Vec3<'env>,
    ) -> Result<AttackRange<'env>> {
        reach::attack_range(env, range)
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

    #[inject(method = "extractSpyglassOverlay", at = head, cancellable)]
    fn hide_spyglass(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::SpyglassOverlay)
    }

    #[inject(method = "extractPortalOverlay", at = head, cancellable)]
    fn hide_portal(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::PortalOverlay)
    }

    #[inject(method = "extractTitle", at = head, cancellable)]
    fn hide_title(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::Title)
    }

    #[inject(method = "extractConfusionOverlay", at = head, cancellable)]
    fn hide_nausea(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::Nausea)
    }

    /// What a pumpkin on the head and powder snow cover the screen with.
    #[inject(method = "extractTextureOverlay", at = head, cancellable)]
    fn hide_texture(
        env: &mut Env,
        #[local(args_only)] texture: Identifier,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        let path = texture.get_path(env)?.to_string();
        match path.as_str() {
            "textures/misc/pumpkinblur.png" => cancel_if_hidden(env, ci, DoRender::PumpkinBlur),
            "textures/misc/powder_snow_outline.png" => {
                cancel_if_hidden(env, ci, DoRender::PowderSnowFog)
            }
            _ => Ok(()),
        }
    }
}
