//! Turns GPUI's primitives into pixels.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use gpui::{
    AtlasTile, Background, BorderStyle, Bounds, ContentMask, Corners, Edges, Hsla,
    MonochromeSprite, PolychromeSprite, Quad, Rgba, ScaledPixels, Shadow, TransformationMatrix,
    Underline, get_gamma_correction_ratios,
};

use super::atlas::{Atlas, Sprite};
use super::shape::{Blurred, Rounded, corner, corner_distance, coverage, ellipse_distance};
use super::{Item, Pixel, Rect};

/// Whole rows of the picture.
pub(super) struct Canvas<'a> {
    pixels: &'a mut [Pixel],
    width: u32,
    top: u32,
}

impl<'a> Canvas<'a> {
    pub(super) const fn new(pixels: &'a mut [Pixel], width: u32, top: u32) -> Self {
        Self { pixels, width, top }
    }

    fn row(&mut self, y: u32, left: u32, right: u32) -> &mut [Pixel] {
        let start = (y - self.top) as usize * self.width as usize;
        &mut self.pixels[start + left as usize..start + right as usize]
    }

    pub(super) fn clear(&mut self, area: Rect) {
        for y in area.top..area.bottom {
            self.row(y, area.left, area.right).fill(Pixel::default());
        }
    }

    /// Blends one color over a part of a row.
    fn fill(&mut self, y: u32, left: u32, right: u32, color: Color) {
        if left >= right {
            return;
        }
        let color = color.to_pixel();
        let row = self.row(y, left, right);
        match color[3] {
            0 => {}
            u8::MAX => row.fill(color),
            _ => {
                for pixel in row {
                    blend(pixel, color);
                }
            }
        }
    }

    /// Blends a color for each pixel of `area`, chosen by the pixel's center.
    fn shade(&mut self, area: Rect, color: impl Fn(f32, f32) -> Color) {
        for y in area.top..area.bottom {
            for (x, pixel) in (area.left..).zip(self.row(y, area.left, area.right)) {
                blend(pixel, color(center(x), center(y)).to_pixel());
            }
        }
    }
}

#[allow(clippy::cast_precision_loss)]
const fn center(at: u32) -> f32 {
    at as f32 + 0.5
}

/// `a * b / 255`, rounded.
#[allow(clippy::cast_possible_truncation)]
const fn scale(a: u8, b: u8) -> u8 {
    let product = a as u32 * b as u32 + 128;
    ((product + (product >> 8)) >> 8) as u8
}

fn blend(below: &mut Pixel, above: Pixel) {
    match above[3] {
        0 => {}
        u8::MAX => *below = above,
        alpha => {
            for (below, above) in below.iter_mut().zip(above) {
                *below = above.saturating_add(scale(*below, u8::MAX - alpha));
            }
        }
    }
}

/// A color that is not multiplied by its alpha.
#[derive(Clone, Copy)]
pub(super) struct Color([f32; 4]);

impl From<Hsla> for Color {
    fn from(color: Hsla) -> Self {
        let Rgba { r, g, b, a } = color.into();
        Self([r, g, b, a])
    }
}

impl Color {
    fn fade(mut self, alpha: f32) -> Self {
        self.0[3] *= alpha;
        self
    }

    /// `above` drawn over this color.
    fn under(self, above: Self) -> Self {
        let (Self([.., below_alpha]), Self([.., above_alpha])) = (self, above);
        let kept = below_alpha * (1.0 - above_alpha);
        let alpha = above_alpha + kept;
        if alpha <= 0.0 {
            return Self([0.0; 4]);
        }
        let mix = |i: usize| (above.0[i] * above_alpha + self.0[i] * kept) / alpha;
        Self([mix(0), mix(1), mix(2), alpha])
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn to_pixel(self) -> Pixel {
        let Self([r, g, b, a]) = self;
        // The cast saturates.
        let byte = |value: f32| value.mul_add(255.0, 0.5) as u8;
        [byte(r * a), byte(g * a), byte(b * a), byte(a)]
    }
}

pub(super) enum Paint {
    Quad(Box<QuadPaint>),
    Shadow(Box<ShadowPaint>),
    Line(Color),
    Wave(Wave),
    Glyph(Glyph),
    Image(Image),
}

impl Paint {
    /// Draws the part in `area`, which must be within the item's own area.
    pub(super) fn draw(&self, canvas: &mut Canvas<'_>, area: Rect) {
        match self {
            Self::Quad(quad) => quad.draw(canvas, area),
            Self::Shadow(shadow) => canvas.shade(area, |x, y| shadow.color(x, y)),
            Self::Line(color) => {
                for y in area.top..area.bottom {
                    canvas.fill(y, area.left, area.right, *color);
                }
            }
            Self::Wave(wave) => canvas.shade(area, |x, y| wave.color(x, y)),
            Self::Glyph(glyph) => glyph.draw(canvas, area),
            Self::Image(image) => canvas.shade(area, |x, y| image.color(x, y)),
        }
    }
}

fn hash_bits(values: impl IntoIterator<Item = f32>, hasher: &mut DefaultHasher) {
    for value in values {
        hasher.write_u32(value.to_bits());
    }
}

fn hash_bounds(bounds: &Bounds<ScaledPixels>, hasher: &mut DefaultHasher) {
    let Bounds { origin, size } = bounds;
    hash_bits(
        [origin.x.0, origin.y.0, size.width.0, size.height.0],
        hasher,
    );
}

fn hash_corners(radii: &Corners<ScaledPixels>, hasher: &mut DefaultHasher) {
    hash_bits(
        [
            radii.top_left.0,
            radii.top_right.0,
            radii.bottom_right.0,
            radii.bottom_left.0,
        ],
        hasher,
    );
}

fn hash_color(color: Hsla, hasher: &mut DefaultHasher) {
    hash_bits([color.h, color.s, color.l, color.a], hasher);
}

fn hash_tile(tile: &AtlasTile, hasher: &mut DefaultHasher) {
    // Each tile has a texture of its own, and ids are not used again.
    hasher.write_u32(tile.tile_id.0);
}

/// Starts the hash of an item with what they all have.
fn hasher(
    kind: u8,
    bounds: &Bounds<ScaledPixels>,
    mask: &ContentMask<ScaledPixels>,
) -> DefaultHasher {
    let mut hasher = DefaultHasher::new();
    hasher.write_u8(kind);
    hash_bounds(bounds, &mut hasher);
    hash_bounds(&mask.bounds, &mut hasher);
    hasher
}

// --- quads --- //

enum Fill {
    Solid(Color),
    Gradient {
        from: Color,
        to: Color,
        /// Multiplied with x and y and added.
        steps: [f32; 3],
    },
}

impl Fill {
    fn new(background: &Background, bounds: &Bounds<ScaledPixels>) -> Self {
        background.as_solid().map_or_else(
            || {
                Gradient::read(background).map_or(Self::Solid(Color([0.0; 4])), |gradient| {
                    gradient.fill(bounds)
                })
            },
            |color| Self::Solid(color.into()),
        )
    }

    fn color(&self, x: f32, y: f32) -> Color {
        match self {
            Self::Solid(color) => *color,
            Self::Gradient { from, to, steps } => {
                let t = (x * steps[0] + y * steps[1] + steps[2]).clamp(0.0, 1.0);
                Color(std::array::from_fn(|i| {
                    from.0[i] + (to.0[i] - from.0[i]) * t
                }))
            }
        }
    }
}

/// The fields of a [`Background`] are private, but it can be serialized. Colors are always
/// mixed in sRGB.
struct Gradient {
    angle: f32,
    stops: [(Hsla, f32); 2],
}

impl Gradient {
    fn read(background: &Background) -> Option<Self> {
        let value = serde_json::to_value(background).ok()?;
        // Patterns are not supported.
        if value.get("tag")? != "LinearGradient" {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let number = |value: &serde_json::Value| value.as_f64().map(|number| number as f32);
        let stop = |index: usize| {
            let stop = value.get("colors")?.get(index)?;
            let color = serde_json::from_value(stop.get("color")?.clone()).ok()?;
            Some((color, number(stop.get("percentage")?)?))
        };
        Some(Self {
            angle: number(value.get("gradient_angle_or_pattern_height")?)?,
            stops: [stop(0)?, stop(1)?],
        })
    }

    fn fill(&self, bounds: &Bounds<ScaledPixels>) -> Fill {
        let (width, height) = (bounds.size.width.0, bounds.size.height.0);
        let [(from, start), (to, end)] = self.stops;
        // CSS measures from the top.
        let (mut down, mut across) = (self.angle % 360.0 - 90.0).to_radians().sin_cos();
        if width > height {
            down *= height / width;
        } else {
            across *= width / height;
        }
        let extent = if across.abs() > down.abs() {
            width
        } else {
            height
        };
        let length = across.hypot(down) * extent;
        let span = if end == start { 1e-9 } else { end - start };
        let steps = if length > 0.0 {
            let (across, down) = (across / (length * span), down / (length * span));
            let x = bounds.origin.x.0 + width / 2.0;
            let y = bounds.origin.y.0 + height / 2.0;
            [across, down, (0.5 - start) / span - x * across - y * down]
        } else {
            [0.0; 3]
        };
        Fill::Gradient {
            from: from.into(),
            to: to.into(),
            steps,
        }
    }
}

pub(super) struct QuadPaint {
    shape: Rounded,
    fill: Fill,
    border: Color,
    dashed: bool,
    /// Top, right, bottom, left.
    borders: [f32; 4],
}

pub(super) fn quad(quad: &Quad) -> Option<Item> {
    let border = Color::from(quad.border_color);
    let Edges {
        top,
        right,
        bottom,
        left,
    } = quad.border_widths;
    let borders = [top.0, right.0, bottom.0, left.0];
    let shows_border = border.0[3] > 0.0 && borders.iter().any(|width| *width > 0.0);
    let fill = Fill::new(&quad.background, &quad.bounds);
    if !shows_border && matches!(fill, Fill::Solid(Color([.., alpha])) if alpha <= 0.0) {
        return None;
    }

    let mut hasher = hasher(0, &quad.bounds, &quad.content_mask);
    match quad.background.as_solid() {
        Some(color) => hash_color(color, &mut hasher),
        None => format!("{:?}", quad.background).hash(&mut hasher),
    }
    hash_color(quad.border_color, &mut hasher);
    hash_corners(&quad.corner_radii, &mut hasher);
    hash_bits(borders, &mut hasher);
    quad.border_style.hash(&mut hasher);

    let shape = Rounded::new(&quad.bounds, &quad.corner_radii);
    let mask = Rect::covered(&quad.content_mask.bounds);
    let opaque = matches!(fill, Fill::Solid(Color([.., alpha])) if alpha >= 1.0).then(|| {
        let inset = ScaledPixels(borders.into_iter().fold(shape.max_radius(), f32::max) + 0.5);
        Rect::covered(&quad.bounds.inset(inset)).intersect(mask)
    });
    Some(Item {
        area: Rect::touched(&quad.bounds).intersect(mask),
        opaque: opaque.filter(|area| !area.is_empty()),
        hash: hasher.finish(),
        paint: Paint::Quad(Box::new(QuadPaint {
            shape,
            fill,
            border,
            dashed: quad.border_style == BorderStyle::Dashed,
            borders: if shows_border { borders } else { [0.0; 4] },
        })),
    })
}

impl QuadPaint {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn draw(&self, canvas: &mut Canvas<'_>, area: Rect) {
        let solid = match self.fill {
            Fill::Solid(_) => !self.dashed,
            Fill::Gradient { .. } => false,
        };
        if !solid {
            canvas.shade(area, |x, y| self.color(x, y));
            return;
        }
        // Between the corners a row has one color.
        let edge = |border: f32| border.max(self.shape.max_radius()) + 1.0;
        let left = (self.shape.left + edge(self.borders[3])).ceil() as u32;
        let right = self.shape.left + self.shape.half_width * 2.0 - edge(self.borders[1]);
        let left = left.clamp(area.left, area.right);
        let right = (right.floor() as u32).clamp(left, area.right);
        for y in area.top..area.bottom {
            let row = |from, to| Rect::new(from, y, to, y + 1);
            canvas.shade(row(area.left, left), |x, y| self.color(x, y));
            canvas.fill(y, left, right, self.color(center(left), center(y)));
            canvas.shade(row(right, area.right), |x, y| self.color(x, y));
        }
    }

    fn color(&self, x: f32, y: f32) -> Color {
        let fill = self.fill.color(x, y);
        let (from_center_x, from_center_y) = self.shape.offset(x, y);
        let radius = self.shape.radii[corner(from_center_x, from_center_y)];
        // An edge without a border is moved outwards, or it would be antialiased.
        let border = |width: f32| if width == 0.0 { -0.5 } else { width };
        let border_x = border(self.borders[if from_center_x < 0.0 { 3 } else { 1 }]);
        let border_y = border(self.borders[if from_center_y < 0.0 { 0 } else { 2 }]);

        // Mirrored into the bottom right corner.
        let corner_x = from_center_x.abs() - self.shape.half_width;
        let corner_y = from_center_y.abs() - self.shape.half_height;
        let (circle_x, circle_y) = (corner_x + radius, corner_y + radius);
        let (inner_x, inner_y) = (corner_x + border_x, corner_y + border_y);
        let outer = corner_distance(circle_x, circle_y, radius);
        let inner = if circle_x <= 0.0 || circle_y <= 0.0 {
            -inner_x.max(inner_y)
        } else if inner_x > 0.0 || inner_y > 0.0 {
            -1.0
        } else if (border_x - border_y).abs() < f32::EPSILON {
            -(outer + border_x)
        } else {
            ellipse_distance(
                circle_x,
                circle_y,
                (radius - border_x).max(0.0),
                (radius - border_y).max(0.0),
            )
        };

        let color = if inner.max(outer) < 0.5 {
            let mut alpha = coverage(inner);
            if self.dashed {
                // Dashes of twice the border's width, with gaps as wide as the border.
                let (along, width) = if circle_x < circle_y {
                    (x - self.shape.left, border_y)
                } else {
                    (y - self.shape.top, border_x)
                };
                alpha *= coverage((along % (width * 3.0)) - width * 2.0);
            }
            fill.under(self.border.fade(alpha))
        } else {
            fill
        };
        color.fade(coverage(outer))
    }
}

// --- shadows --- //

pub(super) struct ShadowPaint {
    color: Color,
    element: Rounded,
    shape: Rounded,
    blurred: Option<Blurred>,
    inset: bool,
}

pub(super) fn shadow(shadow: &Shadow) -> Option<Item> {
    let color = Color::from(shadow.color);
    if color.0[3] <= 0.0 {
        return None;
    }
    let mut hasher = hasher(1, &shadow.bounds, &shadow.content_mask);
    hash_color(shadow.color, &mut hasher);
    hash_bounds(&shadow.shape_bounds, &mut hasher);
    hash_corners(&shadow.corner_radii, &mut hasher);
    hash_corners(&shadow.shape_corner_radii, &mut hasher);
    hash_bits([shadow.blur_radius.0], &mut hasher);
    hasher.write_u8(shadow.inset.as_bool().into());

    let shape = Rounded::new(&shadow.shape_bounds, &shadow.shape_corner_radii);
    let sigma = shadow.blur_radius.0;
    Some(Item {
        area: Rect::touched(&shadow.bounds).intersect(Rect::covered(&shadow.content_mask.bounds)),
        opaque: None,
        hash: hasher.finish(),
        paint: Paint::Shadow(Box::new(ShadowPaint {
            color,
            element: Rounded::new(&shadow.bounds, &shadow.corner_radii),
            shape,
            blurred: (sigma > 0.0).then(|| Blurred::new(shape, sigma)),
            inset: shadow.inset.as_bool(),
        })),
    })
}

impl ShadowPaint {
    fn color(&self, x: f32, y: f32) -> Color {
        let alpha = self.blurred.as_ref().map_or_else(
            || coverage(self.shape.distance(x, y)),
            |blurred| blurred.coverage(x, y),
        );
        self.color.fade(if self.inset {
            (1.0 - alpha) * coverage(self.element.distance(x, y))
        } else {
            alpha
        })
    }
}

// --- underlines --- //

pub(super) struct Wave {
    color: Color,
    left: f32,
    middle: f32,
    height: f32,
    thickness: f32,
}

pub(super) fn underline(underline: &Underline) -> Option<Item> {
    let color = Color::from(underline.color);
    if color.0[3] <= 0.0 {
        return None;
    }
    let bounds = &underline.bounds;
    let mut hasher = hasher(2, bounds, &underline.content_mask);
    hash_color(underline.color, &mut hasher);
    hash_bits([underline.thickness.0], &mut hasher);
    hasher.write_u8(underline.wavy.as_bool().into());
    Some(Item {
        area: Rect::covered(bounds).intersect(Rect::covered(&underline.content_mask.bounds)),
        opaque: None,
        hash: hasher.finish(),
        paint: if underline.wavy.as_bool() {
            Paint::Wave(Wave {
                color,
                left: bounds.origin.x.0,
                middle: bounds.origin.y.0 + bounds.size.height.0 / 2.0,
                height: bounds.size.height.0,
                thickness: underline.thickness.0,
            })
        } else {
            Paint::Line(color)
        },
    })
}

impl Wave {
    fn color(&self, x: f32, y: f32) -> Color {
        let frequency = std::f32::consts::TAU * self.thickness / self.height;
        let amplitude = self.thickness * 0.8 / self.height;
        let (sin, cos) = ((x - self.left) / self.height * frequency).sin_cos();
        let slope = cos * amplitude * frequency;
        let distance =
            (y - self.middle - sin * amplitude * self.height) / slope.mul_add(slope, 1.0).sqrt();
        self.color
            .fade(coverage(distance.abs() - self.thickness / 2.0))
    }
}

// --- sprites --- //

pub(super) struct Glyph {
    sprite: Arc<Sprite>,
    /// The color for each coverage.
    colors: Box<[Pixel; 256]>,
    placement: Placement,
}

enum Placement {
    /// The sprite's pixels are the picture's, from this one on.
    Exact(i64, i64),
    /// Turns a point of the picture into one of the sprite.
    Transformed([f32; 6]),
}

pub(super) fn monochrome_sprite(sprite: &MonochromeSprite, atlas: &Atlas) -> Option<Item> {
    let color = Color::from(sprite.color);
    if color.0[3] <= 0.0 {
        return None;
    }
    let TransformationMatrix {
        rotation_scale: [[xx, xy], [yx, yy]],
        translation: [dx, dy],
    } = sprite.transformation;
    let mut hasher = hasher(3, &sprite.bounds, &sprite.content_mask);
    hash_color(sprite.color, &mut hasher);
    hash_tile(&sprite.tile, &mut hasher);
    hash_bits([xx, xy, yx, yy, dx, dy], &mut hasher);

    let tile = atlas.sprite(&sprite.tile)?;
    #[allow(clippy::cast_precision_loss)]
    let (tile_width, tile_height) = (tile.width as f32, tile.height as f32);
    let Bounds { origin, size } = sprite.bounds;
    let exact = sprite.transformation == TransformationMatrix::unit()
        && (size.width.0 - tile_width).abs() < 0.01
        && (size.height.0 - tile_height).abs() < 0.01;
    let (area, placement) = if exact {
        #[allow(clippy::cast_possible_truncation)]
        let placement = Placement::Exact(origin.x.0.round() as i64, origin.y.0.round() as i64);
        (Rect::touched(&sprite.bounds), placement)
    } else {
        let corners = [
            (origin.x.0, origin.y.0),
            (origin.x.0 + size.width.0, origin.y.0),
            (origin.x.0, origin.y.0 + size.height.0),
            (origin.x.0 + size.width.0, origin.y.0 + size.height.0),
        ]
        .map(|(x, y)| (xx * x + xy * y + dx, yx * x + yy * y + dy));
        let least = |f: fn((f32, f32)) -> f32| corners.map(f).into_iter().fold(f32::MAX, f32::min);
        let most = |f: fn((f32, f32)) -> f32| corners.map(f).into_iter().fold(f32::MIN, f32::max);
        let area = Bounds::from_corners(
            gpui::point(
                ScaledPixels(least(|at| at.0)),
                ScaledPixels(least(|at| at.1)),
            ),
            gpui::point(ScaledPixels(most(|at| at.0)), ScaledPixels(most(|at| at.1))),
        );
        let determinant = xx * yy - xy * yx;
        if determinant == 0.0 || size.width.0 <= 0.0 || size.height.0 <= 0.0 {
            return None;
        }
        let across = tile_width / size.width.0;
        let down = tile_height / size.height.0;
        let inverse = [
            yy / determinant * across,
            -xy / determinant * across,
            ((xy * dy - yy * dx) / determinant - origin.x.0) * across,
            -yx / determinant * down,
            xx / determinant * down,
            ((yx * dx - xx * dy) / determinant - origin.y.0) * down,
        ];
        (Rect::touched(&area), Placement::Transformed(inverse))
    };
    Some(Item {
        area: area.intersect(Rect::covered(&sprite.content_mask.bounds)),
        opaque: None,
        hash: hasher.finish(),
        paint: Paint::Glyph(Glyph {
            sprite: tile,
            colors: glyph_colors(color),
            placement,
        }),
    })
}

/// Text is made bolder the darker it is, and corrected for blending in sRGB, as GPUI does.
fn glyph_colors(color: Color) -> Box<[Pixel; 256]> {
    const ENHANCED_CONTRAST: f32 = 1.0;
    let gamma = get_gamma_correction_ratios(1.8);
    let Color([r, g, b, _]) = color;
    let brightness = r * 0.30 + g * 0.59 + b * 0.11;
    let contrast = ENHANCED_CONTRAST * (4.0 * (0.75 - brightness)).clamp(0.0, 1.0);
    let mut colors = Box::new([Pixel::default(); 256]);
    for (coverage, pixel) in (0_u8..=u8::MAX).zip(colors.iter_mut()) {
        let alpha = f32::from(coverage) / 255.0;
        let alpha = alpha * (contrast + 1.0) / (alpha * contrast + 1.0);
        let correction =
            (gamma[0] * brightness + gamma[1]) * alpha + (gamma[2] * brightness + gamma[3]);
        let alpha = alpha + alpha * (1.0 - alpha) * correction;
        *pixel = color.fade(alpha.clamp(0.0, 1.0)).to_pixel();
    }
    colors
}

impl Glyph {
    fn draw(&self, canvas: &mut Canvas<'_>, area: Rect) {
        let Sprite {
            width,
            height,
            bytes,
        } = &*self.sprite;
        match self.placement {
            Placement::Exact(left, top) => {
                for y in area.top..area.bottom {
                    let Some(row) = usize::try_from(i64::from(y) - top)
                        .ok()
                        .filter(|row| row < height)
                    else {
                        continue;
                    };
                    let row = &bytes[row * width..(row + 1) * width];
                    // The sprite may start before the area or after it.
                    let skipped = usize::try_from(i64::from(area.left) - left).unwrap_or(0);
                    let start = usize::try_from(left - i64::from(area.left)).unwrap_or(0);
                    let pixels = canvas.row(y, area.left, area.right);
                    for (pixel, coverage) in
                        pixels.iter_mut().skip(start).zip(row.iter().skip(skipped))
                    {
                        blend(pixel, self.colors[usize::from(*coverage)]);
                    }
                }
            }
            Placement::Transformed([xx, xy, dx, yx, yy, dy]) => {
                for y in area.top..area.bottom {
                    for (x, pixel) in (area.left..).zip(canvas.row(y, area.left, area.right)) {
                        let (x, y) = (center(x), center(y));
                        let [coverage] =
                            sample::<1>(&self.sprite, xx * x + xy * y + dx, yx * x + yy * y + dy);
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        blend(pixel, self.colors[(coverage + 0.5) as usize & 0xFF]);
                    }
                }
            }
        }
    }
}

/// Reads a sprite between its pixels. Outside of it there is nothing.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap
)]
fn sample<const CHANNELS: usize>(sprite: &Sprite, x: f32, y: f32) -> [f32; CHANNELS] {
    let (x, y) = (x - 0.5, y - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (across, down) = (x - left, y - top);
    let mut sum = [0.0; CHANNELS];
    for (dx, dy, weight) in [
        (0, 0, (1.0 - across) * (1.0 - down)),
        (1, 0, across * (1.0 - down)),
        (0, 1, (1.0 - across) * down),
        (1, 1, across * down),
    ] {
        let (Ok(x), Ok(y)) = (
            usize::try_from(left as i64 + dx),
            usize::try_from(top as i64 + dy),
        ) else {
            continue;
        };
        if x < sprite.width && y < sprite.height {
            let at = (y * sprite.width + x) * CHANNELS;
            for (sum, byte) in sum.iter_mut().zip(&sprite.bytes[at..at + CHANNELS]) {
                *sum += f32::from(*byte) * weight;
            }
        }
    }
    sum
}

pub(super) struct Image {
    sprite: Arc<Sprite>,
    shape: Rounded,
    grayscale: bool,
    opacity: f32,
}

pub(super) fn polychrome_sprite(sprite: &PolychromeSprite, atlas: &Atlas) -> Option<Item> {
    if sprite.opacity <= 0.0 {
        return None;
    }
    let mut hasher = hasher(4, &sprite.bounds, &sprite.content_mask);
    hash_tile(&sprite.tile, &mut hasher);
    hash_corners(&sprite.corner_radii, &mut hasher);
    hash_bits([sprite.opacity], &mut hasher);
    hasher.write_u8(sprite.grayscale.as_bool().into());
    Some(Item {
        area: Rect::covered(&sprite.bounds).intersect(Rect::covered(&sprite.content_mask.bounds)),
        opaque: None,
        hash: hasher.finish(),
        paint: Paint::Image(Image {
            sprite: atlas.sprite(&sprite.tile)?,
            shape: Rounded::new(&sprite.bounds, &sprite.corner_radii),
            grayscale: sprite.grayscale.as_bool(),
            opacity: sprite.opacity,
        }),
    })
}

impl Image {
    #[allow(clippy::cast_precision_loss)]
    fn color(&self, x: f32, y: f32) -> Color {
        let across = self.sprite.width as f32 / (self.shape.half_width * 2.0);
        let down = self.sprite.height as f32 / (self.shape.half_height * 2.0);
        let [b, g, r, a] = sample::<4>(
            &self.sprite,
            (x - self.shape.left) * across,
            (y - self.shape.top) * down,
        )
        .map(|channel| channel / 255.0);
        let color = if self.grayscale {
            let gray = r * 0.2126 + g * 0.7152 + b * 0.0722;
            [gray, gray, gray, a]
        } else {
            [r, g, b, a]
        };
        Color(color).fade(self.opacity * coverage(self.shape.distance(x, y)))
    }
}
