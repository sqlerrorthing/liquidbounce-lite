use bindings::FromJava;
use client::hud::{CaptionDirection, RichText, captions};
use gui::components;
use patchit::Result;
use patchit::prelude::*;

use crate::hud;
use crate::net::minecraft::client::gui::components::SubtitleOverlay;
use crate::net::minecraft::client::gui::{Font, GuiGraphicsExtractor};
use crate::net::minecraft::network::chat::Component;

/// The HUD gets what the game would draw.
#[mixin(target = SubtitleOverlay)]
pub struct SubtitleOverlayMixin;

fn is_replaced() -> bool {
    hud::replaces::<components::ClosedCaptions>()
}

#[mixin_impl]
impl SubtitleOverlayMixin {
    #[inject(method = "extractRenderState", at = head)]
    fn start() {
        captions::clear();
    }

    #[wrap_operation(
        method = "extractRenderState",
        at = invoke("Lnet/minecraft/client/gui/GuiGraphicsExtractor;fill(IIIII)V")
    )]
    #[allow(clippy::too_many_arguments)]
    fn background<'env>(
        env: &mut Env<'env>,
        graphics: GuiGraphicsExtractor<'env>,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        color: i32,
        original: Operation<'env, ()>,
    ) -> Result<()> {
        if !is_replaced() {
            original.call(env, (graphics, left, top, right, bottom, color))?;
        }
        Ok(())
    }

    #[wrap_operation(
        method = "extractRenderState",
        at = invoke("Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Ljava/lang/String;III)V")
    )]
    #[allow(clippy::too_many_arguments)]
    fn arrow<'env>(
        env: &mut Env<'env>,
        graphics: GuiGraphicsExtractor<'env>,
        font: Font<'env>,
        text: JString<'env>,
        x: i32,
        y: i32,
        color: i32,
        original: Operation<'env, ()>,
    ) -> Result<()> {
        if !is_replaced() {
            original.call(env, (graphics, font, text, x, y, color))?;
            return Ok(());
        }
        captions::push_arrow(if text.try_to_string(env)? == "<" {
            CaptionDirection::Left
        } else {
            CaptionDirection::Right
        });
        Ok(())
    }

    #[wrap_operation(
        method = "extractRenderState",
        at = invoke("Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Lnet/minecraft/network/chat/Component;III)V")
    )]
    #[allow(clippy::too_many_arguments)]
    fn text<'env>(
        env: &mut Env<'env>,
        graphics: GuiGraphicsExtractor<'env>,
        font: Font<'env>,
        text: Component<'env>,
        x: i32,
        y: i32,
        color: i32,
        original: Operation<'env, ()>,
    ) -> Result<()> {
        if is_replaced() {
            let text = RichText::from_java(env, text)?;
            // It is gray.
            let [.., brightness] = color.to_be_bytes();
            captions::push_text(text, brightness);
            return Ok(());
        }
        original.call(env, (graphics, font, text, x, y, color))?;
        Ok(())
    }
}
