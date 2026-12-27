//! Turns GPUI's scene into what the game's GPU draws.
//!
//! GPUI's own renderers want a window or a GPU device of their own. The GUI has to lie over
//! the game, so the game draws it, with whatever it runs on: OpenGL or Vulkan. For that a
//! scene becomes a list of [`Instance`]s, one for each rectangle, shadow and glyph, and some
//! for each path. One pair of shaders knows them all, so that a single call draws the whole
//! GUI in order. Their formulas follow GPUI's shaders.

mod atlas;
mod posed;

use gpui::{
    Background, BorderStyle, Bounds, Corners, Edges, Hsla, MonochromeSprite, PathPaint, PathTile,
    PolychromeSprite, PrimitiveBatch, Quad, Rgba, ScaledPixels, Scene, Shadow,
    TransformationMatrix, Underline, get_gamma_correction_ratios,
};

pub(crate) use atlas::Atlas;
pub use atlas::Upload;
pub(crate) use posed::{Posed, mark};

/// Makes two triangles of each [`Instance`]: six vertices without attributes of their own.
pub const VERTEX_SHADER: &str = include_str!("scene/gui.vsh");
/// Expects the texture with the sprites as `Sprites` and the [`PathCurve`]s as `Curves`, and
/// writes colors that are multiplied by their alpha.
pub const FRAGMENT_SHADER: &str = include_str!("scene/gui.fsh");

/// A rectangle of whole pixels; the ends are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Rect {
    #[must_use]
    pub const fn new(left: u32, top: u32, right: u32, bottom: u32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.right.saturating_sub(self.left)
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.bottom.saturating_sub(self.top)
    }

    const fn is_empty(&self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// The pixels whose center is within `bounds`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn covered(bounds: &Bounds<ScaledPixels>) -> Self {
        // A cast of a negative or a huge number saturates.
        let edge = |at: f32| (at - 0.5).ceil() as u32;
        Self {
            left: edge(bounds.origin.x.0),
            top: edge(bounds.origin.y.0),
            right: edge(bounds.origin.x.0 + bounds.size.width.0),
            bottom: edge(bounds.origin.y.0 + bounds.size.height.0),
        }
    }

    /// The pixels `bounds` touches, with one more on each side for antialiasing.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn touched(bounds: &Bounds<ScaledPixels>) -> Self {
        Self {
            left: (bounds.origin.x.0 - 1.0).floor() as u32,
            top: (bounds.origin.y.0 - 1.0).floor() as u32,
            right: (bounds.origin.x.0 + bounds.size.width.0 + 1.0).ceil() as u32,
            bottom: (bounds.origin.y.0 + bounds.size.height.0 + 1.0).ceil() as u32,
        }
    }
}

/// What an [`Instance`] draws. The shader knows the numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// A rectangle with a border. `extra` turns a point into its place in the gradient.
    Quad = 0,
    DashedQuad = 1,
    /// `extra` starts with the blur.
    Shadow = 2,
    /// Also has the element: its bounds in `border_color`, its corners in `sides`.
    InsetShadow = 3,
    Line = 4,
    /// `extra` starts with the thickness.
    Wave = 5,
    /// `shape` and `radii` turn a point into one of the sprite, `sides` is the place of the
    /// sprite in its texture, and `extra` corrects the coverage.
    Glyph = 6,
    /// A tile of a path. `sides` has the first of its [`PathCurve`]s, how many there are, how
    /// often the other curves of the path wind around the point that `shape` starts with, and if
    /// the fill rule is the even-odd one. `extra` is that of a quad.
    Path = 7,
    /// `sides` is the place of the sprite, `extra` has the opacity and if it is gray.
    Image = 8,
}

/// Four numbers of a shader.
pub type Vec4 = [f32; 4];

/// A piece of the outline of a path, which only goes down and only to one side: where it
/// starts and ends, then the quadratic part of the curve between them, and 1 or -1 for the
/// direction that the outline has there.
pub type PathCurve = [Vec4; 2];

/// One thing to draw: the shader's attributes, in [this order](Self::ATTRIBUTES).
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Instance {
    /// The pixels that are drawn: left, top, right and bottom.
    pub area: Vec4,
    /// Left, top, width and height.
    pub shape: Vec4,
    /// Top left, top right, bottom right and bottom left.
    pub radii: Vec4,
    /// Red, green, blue and alpha, like every color here not multiplied by the alpha.
    pub color: Vec4,
    /// The other end of a gradient.
    pub end_color: Vec4,
    pub border_color: Vec4,
    /// The widths of the border: top, right, bottom and left.
    pub sides: Vec4,
    pub extra: Vec4,
    /// The [`Kind`], and the width and height of the picture.
    pub kind: Vec4,
}

impl Instance {
    /// The names of the attributes. Each is a vector of four floats.
    pub const ATTRIBUTES: [&'static str; 9] = [
        "Area",
        "Shape",
        "Radii",
        "Color",
        "EndColor",
        "BorderColor",
        "Sides",
        "Extra",
        "Kind",
    ];

    const EMPTY: Self = Self {
        area: [0.0; 4],
        shape: [0.0; 4],
        radii: [0.0; 4],
        color: [0.0; 4],
        end_color: [0.0; 4],
        border_color: [0.0; 4],
        sides: [0.0; 4],
        extra: [0.0; 4],
        kind: [0.0; 4],
    };

    fn new(kind: Kind, shape: &Bounds<ScaledPixels>, color: Hsla) -> Self {
        Self {
            shape: bounds(shape),
            color: rgba(color),
            kind: [f32::from(kind as u8), 0.0, 0.0, 0.0],
            ..Self::EMPTY
        }
    }

    /// The same for a kind that can have a gradient.
    fn filled(kind: Kind, shape: &Bounds<ScaledPixels>, background: &Background) -> Self {
        let solid = background.as_solid();
        let mut instance = Self::new(kind, shape, solid.unwrap_or_else(gpui::transparent_black));
        instance.end_color = instance.color;
        if solid.is_none()
            && let Some(gradient) = Gradient::read(background)
        {
            gradient.apply(&mut instance);
        }
        instance
    }

    const fn is_filled(&self) -> bool {
        self.color[3] > 0.0 || self.end_color[3] > 0.0
    }
}

/// The instances of everything in `scene` that shows, from the bottom to the top, and the
/// curves of its paths. `poses` are those that the scene has [marks](mark) for.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn instances(
    scene: &Scene,
    width: u32,
    height: u32,
    poses: &[Posed],
) -> (Vec<Instance>, Vec<PathCurve>) {
    let screen = Rect::new(0, 0, width, height);
    let mut instances = Vec::new();
    let mut curves = Vec::new();
    let mut add = |item: Option<(Instance, Rect)>, mask: &Bounds<ScaledPixels>| {
        let Some((mut instance, area)) = item else {
            return;
        };
        let area = area.intersect(Rect::covered(mask)).intersect(screen);
        if !area.is_empty() {
            instance.area = [area.left, area.top, area.right, area.bottom].map(|at| at as f32);
            instance.kind[1..3].copy_from_slice(&[width as f32, height as f32]);
            instances.push(instance);
        }
    };
    let mut posed: Option<&Posed> = None;
    for batch in scene.batches() {
        match batch {
            PrimitiveBatch::Shadows(range) => {
                for it in &scene.shadows[range] {
                    let mut it = *it;
                    if let Some(posed) = posed {
                        posed.shadow(&mut it);
                    }
                    add(shadow(&it), &it.content_mask.bounds);
                }
            }
            PrimitiveBatch::Quads(range) => {
                for it in &scene.quads[range] {
                    if let Some(pose) = posed::marked(it) {
                        posed = pose.and_then(|index| poses.get(index));
                        continue;
                    }
                    let mut it = *it;
                    if let Some(posed) = posed {
                        posed.quad(&mut it);
                    }
                    add(quad(&it), &it.content_mask.bounds);
                }
            }
            PrimitiveBatch::Underlines(range) => {
                for it in &scene.underlines[range] {
                    let mut it = *it;
                    if let Some(posed) = posed {
                        posed.underline(&mut it);
                    }
                    add(underline(&it), &it.content_mask.bounds);
                }
            }
            PrimitiveBatch::MonochromeSprites { range, .. } => {
                for it in &scene.monochrome_sprites[range] {
                    let mut it = *it;
                    if let Some(posed) = posed {
                        posed.monochrome_sprite(&mut it);
                    }
                    add(monochrome_sprite(&it), &it.content_mask.bounds);
                }
            }
            PrimitiveBatch::PolychromeSprites { range, .. } => {
                for it in &scene.polychrome_sprites[range] {
                    let mut it = *it;
                    if let Some(posed) = posed {
                        posed.polychrome_sprite(&mut it);
                    }
                    add(polychrome_sprite(&it), &it.content_mask.bounds);
                }
            }
            PrimitiveBatch::Paths(range) => {
                for it in &scene.paths[range] {
                    let (mut paints, mut tiles) = (Vec::new(), Vec::new());
                    let start = curves.len();
                    it.append_to(&mut paints, &mut curves, &mut tiles);
                    if let Some(posed) = posed {
                        posed.path(&mut paints, &mut curves[start..], &mut tiles);
                    }
                    for paint in &paints {
                        for tile in &tiles {
                            add(path(tile, paint), &paint.content_mask.bounds);
                        }
                    }
                }
            }
            // Never made: the window does not support them.
            PrimitiveBatch::SubpixelSprites { .. }
            | PrimitiveBatch::Surfaces(_)
            | PrimitiveBatch::NativeViews(_) => {}
        }
    }
    let curves = curves.iter().map(|curve: &gpui::PathCurve| {
        let gpui::PathCurve {
            p0, p1, a, sign, ..
        } = curve;
        [[p0.x, p0.y, p1.x, p1.y], [a.x, a.y, *sign, 0.0]]
    });
    (instances, curves.collect())
}

const fn bounds(bounds: &Bounds<ScaledPixels>) -> Vec4 {
    let Bounds { origin, size } = bounds;
    [origin.x.0, origin.y.0, size.width.0, size.height.0]
}

const fn corners(radii: &Corners<ScaledPixels>) -> Vec4 {
    [
        radii.top_left.0,
        radii.top_right.0,
        radii.bottom_right.0,
        radii.bottom_left.0,
    ]
}

fn rgba(color: Hsla) -> Vec4 {
    let Rgba { r, g, b, a } = color.into();
    [r, g, b, a]
}

fn quad(quad: &Quad) -> Option<(Instance, Rect)> {
    let Edges {
        top,
        right,
        bottom,
        left,
    } = quad.border_widths;
    let mut sides = [top.0, right.0, bottom.0, left.0];
    if quad.border_color.a <= 0.0 {
        sides = [0.0; 4];
    }
    let kind = match quad.border_style {
        BorderStyle::Dashed => Kind::DashedQuad,
        BorderStyle::Solid => Kind::Quad,
    };
    let instance = Instance {
        radii: corners(&quad.corner_radii),
        border_color: rgba(quad.border_color),
        sides,
        ..Instance::filled(kind, &quad.bounds, &quad.background)
    };
    let shows = instance.is_filled() || sides.iter().any(|width| *width > 0.0);
    shows.then_some((instance, Rect::touched(&quad.bounds)))
}

#[allow(clippy::cast_precision_loss)]
fn path(tile: &PathTile, paint: &PathPaint) -> Option<(Instance, Rect)> {
    let instance = Instance::filled(Kind::Path, &paint.bounds, &paint.color);
    let instance = Instance {
        shape: [tile.reference.x, tile.reference.y, 0.0, 0.0],
        sides: [
            tile.curve_start as f32,
            tile.curve_count as f32,
            tile.backdrop as f32,
            f32::from(u8::from(paint.even_odd.as_bool())),
        ],
        ..instance
    };
    let corner = |at: gpui::Point<f32>| at.map(ScaledPixels);
    let bounds = Bounds::from_corners(corner(tile.top_left), corner(tile.bottom_right));
    instance
        .is_filled()
        .then_some((instance, Rect::covered(&bounds)))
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

    fn apply(&self, instance: &mut Instance) {
        let [left, top, width, height] = instance.shape;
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
        if length > 0.0 {
            let (across, down) = (across / (length * span), down / (length * span));
            let (x, y) = (left + width / 2.0, top + height / 2.0);
            let offset = (0.5 - start) / span - x * across - y * down;
            instance.extra = [across, down, offset, 0.0];
        }
        instance.color = rgba(from);
        instance.end_color = rgba(to);
    }
}

fn shadow(shadow: &Shadow) -> Option<(Instance, Rect)> {
    let is_inset = shadow.inset.as_bool();
    let kind = if is_inset {
        Kind::InsetShadow
    } else {
        Kind::Shadow
    };
    let mut instance = Instance {
        radii: corners(&shadow.shape_corner_radii),
        extra: [shadow.blur_radius.0, 0.0, 0.0, 0.0],
        ..Instance::new(kind, &shadow.shape_bounds, shadow.color)
    };
    if is_inset {
        instance.border_color = bounds(&shadow.bounds);
        instance.sides = corners(&shadow.corner_radii);
    }
    (shadow.color.a > 0.0).then_some((instance, Rect::touched(&shadow.bounds)))
}

fn underline(underline: &Underline) -> Option<(Instance, Rect)> {
    let kind = if underline.wavy.as_bool() {
        Kind::Wave
    } else {
        Kind::Line
    };
    let instance = Instance {
        extra: [underline.thickness.0, 0.0, 0.0, 0.0],
        ..Instance::new(kind, &underline.bounds, underline.color)
    };
    (underline.color.a > 0.0).then_some((instance, Rect::covered(&underline.bounds)))
}

/// Where a sprite is in the texture.
#[allow(clippy::cast_precision_loss)]
const fn place(tile: &gpui::AtlasTile) -> Vec4 {
    let Bounds { origin, size } = tile.bounds;
    [
        origin.x.0 as f32,
        origin.y.0 as f32,
        size.width.0 as f32,
        size.height.0 as f32,
    ]
}

fn monochrome_sprite(sprite: &MonochromeSprite) -> Option<(Instance, Rect)> {
    let TransformationMatrix {
        rotation_scale: [[xx, xy], [yx, yy]],
        translation: [dx, dy],
    } = sprite.transformation;
    let determinant = xx * yy - xy * yx;
    let [mut left, mut top, width, height] = bounds(&sprite.bounds);
    if sprite.color.a <= 0.0 || determinant == 0.0 || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let place = place(&sprite.tile);
    let [.., tile_width, tile_height] = place;
    let is_exact = sprite.transformation == TransformationMatrix::unit()
        && (width - tile_width).abs() < 0.01
        && (height - tile_height).abs() < 0.01;
    if is_exact {
        // The sprite's pixels become the picture's, so that text is sharp.
        (left, top) = (left.round(), top.round());
    }

    let corners = [
        (left, top),
        (left + width, top),
        (left, top + height),
        (left + width, top + height),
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
    // The way back, from the picture to the sprite.
    let across = tile_width / width;
    let down = tile_height / height;
    let instance = Instance {
        shape: [
            yy / determinant * across,
            -xy / determinant * across,
            ((xy * dy - yy * dx) / determinant - left) * across,
            0.0,
        ],
        radii: [
            -yx / determinant * down,
            xx / determinant * down,
            ((yx * dx - xx * dy) / determinant - top) * down,
            0.0,
        ],
        sides: place,
        extra: text_correction(rgba(sprite.color)),
        ..Instance::new(Kind::Glyph, &sprite.bounds, sprite.color)
    };
    Some((instance, Rect::touched(&area)))
}

/// Text is made bolder the darker it is, and corrected for blending in sRGB, as GPUI does.
/// This is the part that is the same for all pixels: the contrast, then the factor and the
/// offset of the correction.
fn text_correction([r, g, b, _]: Vec4) -> Vec4 {
    const ENHANCED_CONTRAST: f32 = 1.0;
    let gamma = get_gamma_correction_ratios(1.8);
    let brightness = r * 0.30 + g * 0.59 + b * 0.11;
    [
        ENHANCED_CONTRAST * (4.0 * (0.75 - brightness)).clamp(0.0, 1.0),
        gamma[0] * brightness + gamma[1],
        gamma[2] * brightness + gamma[3],
        0.0,
    ]
}

fn polychrome_sprite(sprite: &PolychromeSprite) -> Option<(Instance, Rect)> {
    let instance = Instance {
        radii: corners(&sprite.corner_radii),
        sides: place(&sprite.tile),
        extra: [
            sprite.opacity,
            f32::from(u8::from(sprite.grayscale.as_bool())),
            0.0,
            0.0,
        ],
        ..Instance::new(Kind::Image, &sprite.bounds, gpui::white())
    };
    (sprite.opacity > 0.0).then_some((instance, Rect::covered(&sprite.bounds)))
}
