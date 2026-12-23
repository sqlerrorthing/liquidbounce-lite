use client::Client;
use client::modules::render::{DoRender, FullBright};
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::client::renderer::LightmapRenderStateExtractor;

#[mixin(target = LightmapRenderStateExtractor)]
pub struct LightmapRenderStateExtractorMixin;

#[mixin_impl]
impl LightmapRenderStateExtractorMixin {
    #[modify_variable(method = "extract", at = store, name = "brightnessOption")]
    fn brightness(option: f32) -> f32 {
        let full_bright = Client::get().modules().get::<FullBright>();
        full_bright
            .filter(|full_bright| full_bright.is_running())
            .and_then(|full_bright| Some(full_bright.read()?.gamma(option)))
            .unwrap_or(option)
    }

    /// How much the darkness effect pulses.
    #[modify_variable(method = "extract", at = store, name = "darknessEffectScaleOption")]
    fn darkness(option: f32) -> f32 {
        if hides(DoRender::Darkness) {
            0.0
        } else {
            option
        }
    }
}
