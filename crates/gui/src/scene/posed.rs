//! Parts of a scene that are shown smaller or fainter than they were painted.
//!
//! GPUI can only do that for single sprites. What a pose is for is painted between two
//! [marks](mark): quads over the whole window, which nothing can be sorted across.

use gpui::{
    Background, Bounds, Corners, Edges, Hsla, MonochromeSprite, PaintQuad, PathCurve, PathPaint,
    PathTile, Pixels, Point, PolychromeSprite, Quad, ScaledPixels, Shadow, TransformationMatrix,
    Underline, fill, point,
};

use crate::PlacedPicture;
use crate::pop::Pose;

/// The alpha of a mark: too little to be the color of anything.
const MARK: f32 = 1.0 / 65536.0;

/// A quad for `window`. What is painted after it belongs to the pose with this number, or to
/// none.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn mark(window: Bounds<Pixels>, pose: Option<usize>) -> PaintQuad {
    let number = pose.map_or(0.0, |index| index as f32 + 1.0);
    let color = Hsla {
        h: number,
        s: 0.0,
        l: 0.0,
        a: MARK,
    };
    fill(window, color)
}

/// The number of the pose, if the quad is a mark.
#[allow(
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn marked(quad: &Quad) -> Option<Option<usize>> {
    let color = quad.background.as_solid().filter(|color| color.a == MARK)?;
    Some((color.h as usize).checked_sub(1))
}

/// A pose around a point of the picture, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Posed {
    pub(crate) pose: Pose,
    pub(crate) center: Point<f32>,
}

impl Posed {
    fn length(&self, length: ScaledPixels) -> ScaledPixels {
        ScaledPixels(length.0 * self.pose.scale)
    }

    fn at(&self, at: Point<f32>) -> Point<f32> {
        let move_to = |at: f32, center: f32| center + (at - center) * self.pose.scale;
        point(move_to(at.x, self.center.x), move_to(at.y, self.center.y))
    }

    fn bounds(&self, bounds: Bounds<ScaledPixels>) -> Bounds<ScaledPixels> {
        Bounds {
            origin: self.at(bounds.origin.map(|at| at.0)).map(ScaledPixels),
            size: bounds.size.map(|side| self.length(side)),
        }
    }

    fn corners(&self, corners: Corners<ScaledPixels>) -> Corners<ScaledPixels> {
        corners.map(|radius| self.length(*radius))
    }

    fn edges(&self, edges: Edges<ScaledPixels>) -> Edges<ScaledPixels> {
        edges.map(|width| self.length(*width))
    }

    fn color(&self, color: Hsla) -> Hsla {
        color.opacity(self.pose.opacity)
    }

    fn background(&self, background: Background) -> Background {
        background.opacity(self.pose.opacity)
    }

    pub(super) fn quad(&self, quad: &mut Quad) {
        quad.bounds = self.bounds(quad.bounds);
        quad.content_mask.bounds = self.bounds(quad.content_mask.bounds);
        quad.background = self.background(quad.background);
        quad.border_color = self.color(quad.border_color);
        quad.corner_radii = self.corners(quad.corner_radii);
        quad.border_widths = self.edges(quad.border_widths);
    }

    pub(super) fn shadow(&self, shadow: &mut Shadow) {
        shadow.bounds = self.bounds(shadow.bounds);
        shadow.shape_bounds = self.bounds(shadow.shape_bounds);
        shadow.content_mask.bounds = self.bounds(shadow.content_mask.bounds);
        shadow.corner_radii = self.corners(shadow.corner_radii);
        shadow.shape_corner_radii = self.corners(shadow.shape_corner_radii);
        shadow.blur_radius = self.length(shadow.blur_radius);
        shadow.color = self.color(shadow.color);
    }

    pub(super) fn underline(&self, underline: &mut Underline) {
        underline.bounds = self.bounds(underline.bounds);
        underline.content_mask.bounds = self.bounds(underline.content_mask.bounds);
        underline.thickness = self.length(underline.thickness);
        underline.color = self.color(underline.color);
    }

    pub(super) fn monochrome_sprite(&self, sprite: &mut MonochromeSprite) {
        let scale = self.pose.scale;
        let transformation = TransformationMatrix {
            rotation_scale: [[scale, 0.0], [0.0, scale]],
            translation: [self.center.x, self.center.y].map(|at| at * (1.0 - scale)),
        };
        sprite.transformation = transformation.compose(sprite.transformation);
        sprite.content_mask.bounds = self.bounds(sprite.content_mask.bounds);
        sprite.color = self.color(sprite.color);
    }

    pub(super) fn polychrome_sprite(&self, sprite: &mut PolychromeSprite) {
        sprite.bounds = self.bounds(sprite.bounds);
        sprite.content_mask.bounds = self.bounds(sprite.content_mask.bounds);
        sprite.corner_radii = self.corners(sprite.corner_radii);
        sprite.opacity *= self.pose.opacity;
    }

    pub(super) fn path(
        &self,
        paints: &mut [PathPaint],
        curves: &mut [PathCurve],
        tiles: &mut [PathTile],
    ) {
        for paint in paints {
            paint.bounds = self.bounds(paint.bounds);
            paint.content_mask.bounds = self.bounds(paint.content_mask.bounds);
            paint.color = self.background(paint.color);
        }
        for curve in curves {
            (curve.p0, curve.p1) = (self.at(curve.p0), self.at(curve.p1));
            curve.a = curve.a.map(|part| part * self.pose.scale);
        }
        for tile in tiles {
            tile.top_left = self.at(tile.top_left);
            tile.bottom_right = self.at(tile.bottom_right);
            tile.reference = self.at(tile.reference);
        }
    }

    /// The game cannot draw items fainter, so they also become smaller around their middle.
    pub(crate) fn picture(&self, picture: &mut PlacedPicture) {
        let [x, y] = picture.position.map(|at| at + picture.size / 2.0);
        let middle = self.at(point(x, y));
        picture.size *= self.pose.scale * self.pose.opacity;
        picture.position = [middle.x, middle.y].map(|at| at - picture.size / 2.0);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Scene, px, red, size};

    use super::super::instances;
    use super::*;

    #[test]
    fn only_what_is_between_the_marks_has_the_pose() {
        let bounds = |at: f32, side: f32| Bounds {
            origin: point(ScaledPixels(at), ScaledPixels(at)),
            size: size(ScaledPixels(side), ScaledPixels(side)),
        };
        let window = Bounds::new(Point::default(), size(px(100.0), px(100.0)));
        let quad = |bounds: Bounds<ScaledPixels>, background: Background| Quad {
            order: 0,
            border_style: gpui::BorderStyle::Solid,
            bounds,
            content_mask: gpui::ContentMask {
                bounds: window.scale(1.0),
            },
            background,
            border_color: gpui::transparent_black(),
            corner_radii: Corners::default(),
            border_widths: Edges::default(),
        };
        let mut scene = Scene::default();
        let red = || red().into();
        scene.insert_primitive(quad(bounds(0.0, 10.0), red()));
        scene.insert_primitive(quad(window.scale(1.0), mark(window, Some(0)).background));
        scene.insert_primitive(quad(bounds(40.0, 20.0), red()));
        scene.insert_primitive(quad(window.scale(1.0), mark(window, None).background));
        scene.insert_primitive(quad(bounds(80.0, 10.0), red()));
        scene.finish();
        let posed = Posed {
            pose: Pose {
                scale: 0.5,
                opacity: 0.25,
            },
            center: point(50.0, 50.0),
        };
        let (instances, _) = instances(&scene, 100, 100, &[posed]);
        let drawn: Vec<_> = instances.iter().map(|it| (it.shape, it.color[3])).collect();
        assert_eq!(
            drawn,
            [
                ([0.0, 0.0, 10.0, 10.0], 1.0),
                ([45.0, 45.0, 10.0, 10.0], 0.25),
                ([80.0, 80.0, 10.0, 10.0], 1.0),
            ]
        );
    }
}
