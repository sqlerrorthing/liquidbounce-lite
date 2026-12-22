//! Draws GPUI's scene on the CPU.
//!
//! GPUI's own renderers want a window or a GPU device of their own, and the headless
//! one paints over an opaque background. The GUI has to lie over the game, so it is
//! drawn here with premultiplied alpha, and the game uploads the pixels that changed.
//! The formulas follow GPUI's shaders.

mod atlas;
mod paint;
mod shape;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::thread;

use gpui::{Bounds, PrimitiveBatch, ScaledPixels, Scene};
use parking_lot::Mutex;

pub(crate) use atlas::Atlas;
use paint::{Cache, Canvas, Paint};

/// Red, green, blue and alpha; the colors are multiplied by the alpha.
pub(crate) type Pixel = [u8; 4];

const TILE_WIDTH: u32 = 256;
const TILE_HEIGHT: u32 = 64;
/// More threads than this do not pay off, and the game needs cores too.
const MAX_THREADS: usize = 4;
const TILES_PER_THREAD: usize = 16;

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

    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    pub(crate) fn contains(&self, other: &Self) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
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

/// Something to draw, and where it may leave pixels.
struct Item {
    area: Rect,
    /// Within it, everything below is covered.
    opaque: Option<Rect>,
    /// Two items with equal hashes draw the same.
    hash: u64,
    paint: Paint,
}

/// Keeps the last picture, to draw again only what has changed.
#[derive(Default)]
pub(crate) struct Rasterizer {
    width: u32,
    height: u32,
    pixels: Vec<Pixel>,
    /// What each tile was drawn from.
    tiles: Vec<u64>,
    cache: Cache,
}

impl Rasterizer {
    pub(crate) const fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(crate) fn pixels(&self) -> &[Pixel] {
        &self.pixels
    }

    /// Draws `scene` and returns the parts of the picture that changed.
    pub(crate) fn draw(
        &mut self,
        scene: &Scene,
        atlas: &Atlas,
        width: u32,
        height: u32,
    ) -> Vec<Rect> {
        let columns = width.div_ceil(TILE_WIDTH);
        let rows = height.div_ceil(TILE_HEIGHT);
        let resized = (width, height) != self.size();
        if resized {
            (self.width, self.height) = (width, height);
            self.pixels = vec![Pixel::default(); width as usize * height as usize];
            self.tiles = vec![0; columns as usize * rows as usize];
        }
        if width == 0 || height == 0 {
            return Vec::new();
        }

        let items = items(
            scene,
            atlas,
            &mut self.cache,
            Rect::new(0, 0, width, height),
        );
        self.cache.trim();
        let mut hashers = vec![DefaultHasher::new(); self.tiles.len()];
        for item in &items {
            for row in item.area.top / TILE_HEIGHT..item.area.bottom.div_ceil(TILE_HEIGHT) {
                for column in item.area.left / TILE_WIDTH..item.area.right.div_ceil(TILE_WIDTH) {
                    item.hash
                        .hash(&mut hashers[(row * columns + column) as usize]);
                }
            }
        }

        let mut dirty = Vec::new();
        for (index, hasher) in (0..).zip(hashers) {
            let hash = hasher.finish();
            if std::mem::replace(&mut self.tiles[index as usize], hash) != hash {
                dirty.push(index);
            }
        }
        self.draw_tiles(&items, &dirty, columns);

        if resized {
            return vec![Rect::new(0, 0, width, height)];
        }
        let tiles = dirty
            .iter()
            .map(|index| tile(index % columns, index / columns, width, height));
        join(tiles)
    }

    fn draw_tiles(&mut self, items: &[Item], dirty: &[u32], columns: u32) {
        let (width, height) = self.size();
        let row_len = width as usize * TILE_HEIGHT as usize;
        let mut bands: Vec<_> = (0..)
            .zip(self.pixels.chunks_mut(row_len))
            .filter_map(|(row, pixels)| {
                let start = dirty.partition_point(|index| index / columns < row);
                let end = dirty.partition_point(|index| index / columns <= row);
                (start < end).then(|| (row, &dirty[start..end], pixels))
            })
            .collect();
        // Starting a thread takes longer than drawing a few tiles.
        let threads = (dirty.len() / TILES_PER_THREAD + 1)
            .min(bands.len())
            .min(MAX_THREADS)
            .min(thread::available_parallelism().map_or(1, |threads| (threads.get() / 2).max(1)));
        // From the bottom: `pop` takes the last one.
        bands.reverse();
        let bands = Mutex::new(bands);
        let work = || {
            loop {
                let band = bands.lock().pop();
                let Some((row, tiles, pixels)) = band else {
                    break;
                };
                let mut canvas = Canvas::new(pixels, width, row * TILE_HEIGHT);
                for index in tiles {
                    draw_tile(
                        &mut canvas,
                        items,
                        tile(index % columns, row, width, height),
                    );
                }
            }
        };
        thread::scope(|scope| {
            for _ in 1..threads {
                scope.spawn(work);
            }
            work();
        });
    }
}

fn tile(column: u32, row: u32, width: u32, height: u32) -> Rect {
    let (left, top) = (column * TILE_WIDTH, row * TILE_HEIGHT);
    Rect::new(
        left,
        top,
        (left + TILE_WIDTH).min(width),
        (top + TILE_HEIGHT).min(height),
    )
}

/// Joins neighbors, which come row by row, into larger rectangles.
fn join(tiles: impl Iterator<Item = Rect>) -> Vec<Rect> {
    let mut rows: Vec<Rect> = Vec::new();
    for tile in tiles {
        match rows.last_mut() {
            Some(row) if row.top == tile.top && row.right == tile.left => row.right = tile.right,
            _ => rows.push(tile),
        }
    }
    let mut joined: Vec<Rect> = Vec::new();
    for row in rows {
        let above = joined.iter_mut().find(|above| {
            above.bottom == row.top && above.left == row.left && above.right == row.right
        });
        match above {
            Some(above) => above.bottom = row.bottom,
            None => joined.push(row),
        }
    }
    joined
}

fn draw_tile(canvas: &mut Canvas<'_>, items: &[Item], tile: Rect) {
    let covered_by = items
        .iter()
        .rposition(|item| item.opaque.is_some_and(|area| area.contains(&tile)));
    if covered_by.is_none() {
        canvas.clear(tile);
    }
    for item in &items[covered_by.unwrap_or(0)..] {
        let area = item.area.intersect(tile);
        if !area.is_empty() {
            item.paint.draw(canvas, area);
        }
    }
}

/// Everything in `scene` that shows, from the bottom to the top.
fn items(scene: &Scene, atlas: &Atlas, cache: &mut Cache, screen: Rect) -> Vec<Item> {
    fn all<T>(
        from: &[T],
        range: Range<usize>,
        items: &mut Vec<Item>,
        f: impl FnMut(&T) -> Option<Item>,
    ) {
        items.extend(from[range].iter().filter_map(f));
    }

    let mut items = Vec::new();
    for batch in scene.batches() {
        match batch {
            PrimitiveBatch::Shadows(range) => {
                all(&scene.shadows, range, &mut items, |shadow| {
                    paint::shadow(shadow, cache)
                });
            }
            PrimitiveBatch::Quads(range) => all(&scene.quads, range, &mut items, paint::quad),
            PrimitiveBatch::Underlines(range) => {
                all(&scene.underlines, range, &mut items, paint::underline);
            }
            PrimitiveBatch::MonochromeSprites { range, .. } => {
                all(&scene.monochrome_sprites, range, &mut items, |sprite| {
                    paint::monochrome_sprite(sprite, atlas, cache)
                });
            }
            PrimitiveBatch::PolychromeSprites { range, .. } => {
                all(&scene.polychrome_sprites, range, &mut items, |sprite| {
                    paint::polychrome_sprite(sprite, atlas)
                });
            }
            // GPUI keeps the outlines of paths to itself. The GUI paints none.
            PrimitiveBatch::Paths(_)
            // Never made: the window does not support them.
            | PrimitiveBatch::SubpixelSprites { .. }
            | PrimitiveBatch::Surfaces(_)
            | PrimitiveBatch::NativeViews(_) => {}
        }
    }
    items.retain_mut(|item| {
        item.area = item.area.intersect(screen);
        !item.area.is_empty()
    });
    items
}

#[cfg(test)]
mod tests {
    use super::{Rect, join};

    #[test]
    fn neighbors_are_joined() {
        let tiles = [
            Rect::new(0, 0, 4, 4),
            Rect::new(4, 0, 8, 4),
            Rect::new(12, 0, 16, 4),
            Rect::new(0, 4, 4, 8),
            Rect::new(4, 4, 8, 8),
            Rect::new(0, 8, 4, 12),
        ];
        let joined = join(tiles.into_iter());
        assert_eq!(
            joined,
            [
                Rect::new(0, 0, 8, 8),
                Rect::new(12, 0, 16, 4),
                Rect::new(0, 8, 4, 12)
            ]
        );
    }
}
