//! Shapes text and draws glyphs with cosmic-text.
//!
//! GPUI has the same in `gpui_renderer_wgpu`, but together with a renderer that the GUI
//! has no use for and that would be a good part of the library.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use cosmic_text::{
    Attrs, AttrsList, Ellipsize, Family, FontSystem, Hinting, ShapeBuffer, ShapeLine, Shaping,
    Weight, Wrap, fontdb,
};
use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, Pixels,
    PlatformTextSystem, RenderGlyphParams, SUBPIXEL_VARIANTS_X, SUBPIXEL_VARIANTS_Y, ShapedGlyph,
    ShapedGlyphs, ShapedRun, Size, TextRenderingMode, point, size,
};
use parking_lot::Mutex;
use swash::scale::image::{Content, Image};
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Format, Vector};

use super::FONT;

const FONTS: [&[u8]; 3] = [
    include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
];

/// Everything is written in [`FONT`], whatever font is asked for: the system may not have
/// any other. What that font lacks comes from the system's, if one has it.
pub(super) struct TextSystem(Mutex<State>);

struct State {
    fonts: FontSystem,
    /// By [`FontId`].
    loaded: Vec<LoadedFont>,
    ids: HashMap<fontdb::ID, FontId>,
    shapes: ShapeBuffer,
    scaler: ScaleContext,
    /// Glyphs that were drawn to measure them. They are asked for next.
    drawn: HashMap<RenderGlyphParams, Image>,
}

struct LoadedFont {
    font: Arc<cosmic_text::Font>,
    weight: Weight,
    is_emoji: bool,
}

impl TextSystem {
    pub(super) fn new() -> Result<Self> {
        let mut state = State {
            fonts: FontSystem::new(),
            loaded: Vec::new(),
            ids: HashMap::new(),
            shapes: ShapeBuffer::default(),
            scaler: ScaleContext::new(),
            drawn: HashMap::new(),
        };
        for font in FONTS {
            let source = fontdb::Source::Binary(Arc::new(font));
            for id in state.fonts.db_mut().load_font_source(source) {
                state.load(id)?;
            }
        }
        Ok(Self(Mutex::new(state)))
    }
}

impl State {
    fn load(&mut self, id: fontdb::ID) -> Result<FontId> {
        if let Some(id) = self.ids.get(&id) {
            return Ok(*id);
        }
        let face = self.fonts.db().face(id).context("no such font")?;
        let (weight, is_emoji) = (face.weight, face.post_script_name.contains("Emoji"));
        let font = self
            .fonts
            .get_font(id, weight)
            .context("the font cannot be read")?;
        let loaded = FontId(self.loaded.len());
        self.loaded.push(LoadedFont {
            font,
            weight,
            is_emoji,
        });
        self.ids.insert(id, loaded);
        Ok(loaded)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&mut self, params: &RenderGlyphParams) -> Result<Option<Image>> {
        let scale = params.scale_factor;
        let offset = |variant: u8, variants: u8| f32::from(variant) / f32::from(variants) / scale;
        let offset = Vector::new(
            offset(params.subpixel_variant.x, SUBPIXEL_VARIANTS_X),
            offset(params.subpixel_variant.y, SUBPIXEL_VARIANTS_Y),
        );
        let mut scaler = self
            .scaler
            .builder(self.loaded[params.font_id.0].font.as_swash())
            .size(params.font_size.as_f32() * scale)
            .hint(true)
            .build();
        let sources: &[Source] = if params.is_emoji {
            &[
                Source::ColorOutline(0),
                Source::ColorBitmap(StrikeWith::BestFit),
                Source::Outline,
            ]
        } else {
            &[Source::Bitmap(StrikeWith::ExactSize), Source::Outline]
        };
        let glyph = u16::try_from(params.glyph_id.0)?;
        Ok(Render::new(sources)
            .format(Format::Alpha)
            .offset(offset)
            .render(&mut scaler, glyph))
    }

    fn layout(&mut self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut attributes = AttrsList::new(&Attrs::new());
        let mut start = 0;
        for run in runs {
            let attrs = Attrs::new()
                .family(Family::Name(FONT))
                .weight(self.loaded[run.font_id.0].weight);
            attributes.add_span(start..start + run.len, &attrs);
            start += run.len;
        }
        let shape = ShapeLine::new(&mut self.fonts, text, &attributes, Shaping::Advanced, 4);
        let mut lines = Vec::with_capacity(1);
        // GPUI wraps lines itself.
        shape.layout_to_buffer(
            &mut self.shapes,
            font_size.as_f32(),
            None,
            Wrap::None,
            Ellipsize::None,
            None,
            &mut lines,
            None,
            Hinting::Disabled,
        );
        let mut layout = LineLayout {
            font_size,
            len: text.len(),
            ..LineLayout::default()
        };
        let Some(line) = lines.first() else {
            return layout;
        };
        layout.width = line.w.into();
        layout.ascent = line.max_ascent.into();
        layout.descent = line.max_descent.into();
        let mut runs: Vec<(FontId, Vec<ShapedGlyph>)> = Vec::new();
        for glyph in &line.glyphs {
            let Ok(font_id) = self.load(glyph.font_id) else {
                continue;
            };
            let shaped = ShapedGlyph {
                id: GlyphId(glyph.glyph_id.into()),
                position: point(
                    (glyph.x + glyph.x_offset * font_size.as_f32()).into(),
                    (glyph.y - glyph.y_offset * font_size.as_f32()).into(),
                ),
                index: glyph.start,
                is_emoji: self.loaded[font_id.0].is_emoji,
            };
            match runs.last_mut() {
                Some((font, glyphs)) if *font == font_id => glyphs.push(shaped),
                _ => runs.push((font_id, vec![shaped])),
            }
        }
        layout.runs = runs
            .into_iter()
            .map(|(font_id, glyphs)| ShapedRun {
                font_id,
                glyphs: ShapedGlyphs::from_vec(glyphs),
            })
            .collect();
        layout
    }
}

/// Puts spaces of the same length in place of what would start a new line.
fn single_line(text: &str) -> Cow<'_, str> {
    let is_break = |letter: char| {
        matches!(
            letter,
            '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}'
        )
    };
    if !text.contains(is_break) {
        return text.into();
    }
    let mut line = String::with_capacity(text.len());
    for letter in text.chars() {
        if is_break(letter) {
            line.extend(std::iter::repeat_n(' ', letter.len_utf8()));
        } else {
            line.push(letter);
        }
    }
    line.into()
}

impl PlatformTextSystem for TextSystem {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> Result<()> {
        bail!("the GUI has one font");
    }

    fn all_font_names(&self) -> Vec<String> {
        vec![FONT.to_owned()]
    }

    /// The one of the closest weight.
    fn font_id(&self, font: &Font) -> Result<FontId> {
        let state = self.0.lock();
        let distance = |id: &usize| (f32::from(state.loaded[*id].weight.0) - font.weight.0).abs();
        (0..FONTS.len())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map(FontId)
            .context("no fonts")
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        let state = self.0.lock();
        let metrics = state.loaded[font.0].font.as_swash().metrics(&[]);
        FontMetrics {
            units_per_em: metrics.units_per_em.into(),
            ascent: metrics.ascent,
            descent: -metrics.descent,
            line_gap: metrics.leading,
            underline_position: metrics.underline_offset,
            underline_thickness: metrics.stroke_size,
            cap_height: metrics.cap_height,
            x_height: metrics.x_height,
            bounding_box: Bounds {
                origin: point(0.0, 0.0),
                size: size(metrics.max_width, metrics.ascent + metrics.descent),
            },
        }
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        Ok(Bounds {
            origin: point(0.0, 0.0),
            size: self.advance(font, glyph)?,
        })
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        let state = self.0.lock();
        let metrics = state.loaded[font.0].font.as_swash().glyph_metrics(&[]);
        let glyph = u16::try_from(glyph.0)?;
        Ok(size(
            metrics.advance_width(glyph),
            metrics.advance_height(glyph),
        ))
    }

    fn glyph_for_char(&self, font: FontId, letter: char) -> Option<GlyphId> {
        let state = self.0.lock();
        let glyph = state.loaded[font.0].font.as_swash().charmap().map(letter);
        (glyph != 0).then(|| GlyphId(glyph.into()))
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        let mut state = self.0.lock();
        let Some(image) = state.draw(params)? else {
            return Ok(Bounds::default());
        };
        let place = image.placement;
        if place.width > 0 && place.height > 0 {
            state.drawn.insert(params.clone(), image);
        }
        Ok(Bounds {
            origin: point(place.left.into(), (-place.top).into()),
            size: size(place.width.into(), place.height.into()),
        })
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        let mut state = self.0.lock();
        let image = match state.drawn.remove(params) {
            Some(image) => image,
            None => state.draw(params)?.context("the glyph is empty")?,
        };
        let mut pixels = image.data;
        if image.content != Content::Mask {
            // GPUI has blue first.
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok((bounds.size, pixels))
    }

    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.0.lock().layout(&single_line(text), size, runs)
    }

    fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> TextRenderingMode {
        TextRenderingMode::Grayscale
    }
}

#[cfg(test)]
mod tests {
    use gpui::{FontWeight, font, px};

    use super::*;

    #[test]
    fn any_font_is_replaced() {
        let system = TextSystem::new().unwrap();
        let id = |font: Font| system.font_id(&font).unwrap();
        assert_eq!(id(font("A font that nobody has")), id(font(FONT)));
        let mut semibold = font(FONT);
        semibold.weight = FontWeight::BOLD;
        assert_eq!(id(semibold), FontId(2));
    }

    #[test]
    fn text_is_laid_out_in_one_line() {
        let system = TextSystem::new().unwrap();
        let font = system.font_id(&font(FONT)).unwrap();
        let layout = |text: &str| {
            let run = FontRun {
                len: text.len(),
                font_id: font,
            };
            system.layout_line(text, px(14.0), &[run])
        };
        let line = layout("Привет\nworld\u{2029}!");
        assert_eq!(line.len, "Привет\nworld\u{2029}!".len());
        assert!(line.width > layout("Привет").width);
        assert_eq!(line.runs.len(), 1, "one font has it all");
        assert_eq!(layout("").width, px(0.0));
    }
}
