//! The system's text, with the GUI's own font in place of every missing one.

use std::borrow::Cow;
use std::sync::Arc;

use anyhow::Result;
use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, Hsla, LineLayout,
    MissingGlyphSink, Pixels, PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode,
};
use gpui_renderer_wgpu::CosmicTextSystem;

use super::FONT;

const FONTS: [&[u8]; 3] = [
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
];

/// GPUI panics if the system has neither the font it looks for nor one of its fallbacks,
/// and gpui-component looks for system fonts even though the GUI uses none. Everything but
/// [`font_id`](PlatformTextSystem::font_id) is passed on.
pub(super) struct TextSystem(CosmicTextSystem);

impl TextSystem {
    pub(super) fn new() -> Result<Self> {
        let system = CosmicTextSystem::new(FONT);
        system.add_fonts(FONTS.map(Into::into).into())?;
        Ok(Self(system))
    }
}

impl PlatformTextSystem for TextSystem {
    fn font_id(&self, font: &Font) -> Result<FontId> {
        self.0.font_id(font).or_else(|_| {
            self.0.font_id(&Font {
                family: FONT.into(),
                ..font.clone()
            })
        })
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.0.add_fonts(fonts)
    }

    fn set_missing_glyph_sink(&self, sink: Option<Arc<dyn MissingGlyphSink>>) {
        self.0.set_missing_glyph_sink(sink);
    }

    fn all_font_names(&self) -> Vec<String> {
        self.0.all_font_names()
    }

    fn prewarm_fonts(&self, fonts: &[FontId]) {
        self.0.prewarm_fonts(fonts);
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.0.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        self.0.typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        self.0.advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, char: char) -> Option<GlyphId> {
        self.0.glyph_for_char(font, char)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.0.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.0.rasterize_glyph(params, bounds)
    }

    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.0.layout_line(text, size, runs)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        self.0.recommended_rendering_mode(font, size)
    }

    fn glyph_dilation_for_color(&self, color: Hsla) -> u8 {
        self.0.glyph_dilation_for_color(color)
    }
}

#[cfg(test)]
mod tests {
    use gpui::font;

    use super::*;

    #[test]
    fn a_missing_font_is_replaced() {
        let system = TextSystem::new().unwrap();
        let missing = system.font_id(&font("A font that nobody has")).unwrap();
        assert_eq!(missing, system.font_id(&font(FONT)).unwrap());
    }
}
