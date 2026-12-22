//! Glyphs, icons and images, side by side in one texture of the game.

use std::borrow::Cow;
use std::collections::HashMap;

use anyhow::{Result, ensure};
use etagere::{AllocId, BucketedAtlasAllocator, size2};
use gpui::{
    AtlasBackend, AtlasInvalidationFlag, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind,
    AtlasTile, Bounds, DevicePixels, PlatformAtlas, Size, TileId, point,
};
use parking_lot::Mutex;

use super::Rect;

const FIRST_SIZE: i32 = 1024;
/// Every GPU the game runs on has textures of this size.
const MAX_SIZE: i32 = 8192;

/// New pixels for a part of the texture with the sprites.
#[derive(Debug, Clone)]
pub struct Upload {
    pub area: Rect,
    /// Row by row: red, green, blue and alpha. All four are the coverage for a glyph or an
    /// icon, which gets its color when it is drawn.
    pub pixels: Vec<u8>,
}

struct Sprites {
    /// The width and height of the texture. It only grows, and everything keeps its place.
    size: i32,
    allocator: BucketedAtlasAllocator,
    /// To fill the texture again after it grew.
    sprites: HashMap<u32, Upload>,
    /// What the texture lacks.
    uploads: Vec<Upload>,
}

impl Default for Sprites {
    fn default() -> Self {
        Self {
            size: FIRST_SIZE,
            allocator: BucketedAtlasAllocator::new(size2(FIRST_SIZE, FIRST_SIZE)),
            sprites: HashMap::default(),
            uploads: Vec::default(),
        }
    }
}

impl Sprites {
    fn grow(&mut self) -> Result<()> {
        ensure!(self.size < MAX_SIZE, "there are too many glyphs and icons");
        self.size *= 2;
        self.allocator.grow(size2(self.size, self.size));
        self.uploads = self.sprites.values().cloned().collect();
        Ok(())
    }
}

impl AtlasBackend for Sprites {
    fn insert(
        &mut self,
        kind: AtlasTextureKind,
        _: bool,
        size: Size<DevicePixels>,
        bytes: &[u8],
    ) -> Result<AtlasTile> {
        let (width, height) = (size.width.0, size.height.0);
        let allocation = loop {
            match self.allocator.allocate(size2(width, height)) {
                Some(allocation) => break allocation,
                None => self.grow()?,
            }
        };
        let origin = allocation.rectangle.min;
        let (left, top) = (u32::try_from(origin.x)?, u32::try_from(origin.y)?);
        let upload = Upload {
            area: Rect::new(
                left,
                top,
                left + u32::try_from(width)?,
                top + u32::try_from(height)?,
            ),
            pixels: match kind {
                AtlasTextureKind::Monochrome => bytes.iter().flat_map(|byte| [*byte; 4]).collect(),
                AtlasTextureKind::Polychrome | AtlasTextureKind::Subpixel => {
                    let (pixels, _) = bytes.as_chunks::<4>();
                    pixels
                        .iter()
                        .flat_map(|&[b, g, r, a]| [r, g, b, a])
                        .collect()
                }
            },
        };
        let tile_id = TileId::from(allocation.id);
        self.uploads.push(upload.clone());
        self.sprites.insert(tile_id.0, upload);
        Ok(AtlasTile {
            texture_id: AtlasTextureId { index: 0, kind },
            tile_id,
            padding: 0,
            bounds: Bounds {
                origin: point(DevicePixels(origin.x), DevicePixels(origin.y)),
                size,
            },
        })
    }

    fn remove(&mut self, tile: AtlasTile) {
        if self.sprites.remove(&tile.tile_id.0).is_some() {
            self.allocator.deallocate(AllocId::from(tile.tile_id));
        }
    }

    fn texture_bytes(&self, _: AtlasTextureId) -> usize {
        usize::try_from(self.size).map_or(0, |size| size * size * 4)
    }
}

pub(crate) struct Atlas {
    state: Mutex<AtlasState<Sprites>>,
    glyphs_invalidated: AtlasInvalidationFlag,
}

impl Default for Atlas {
    fn default() -> Self {
        let state = AtlasState::new(Sprites::default());
        Self {
            glyphs_invalidated: state.glyphs_invalidated_flag(),
            state: Mutex::new(state),
        }
    }
}

impl Atlas {
    /// The size of the texture, and what it lacks since the last call. All of it does when
    /// the size is another one.
    pub(crate) fn take_uploads(&self) -> (u32, Vec<Upload>) {
        let sprites = &mut self.state.lock().backend;
        (
            sprites.size.unsigned_abs(),
            std::mem::take(&mut sprites.uploads),
        )
    }
}

impl PlatformAtlas for Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.state.lock().get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.state.lock().remove(key);
    }

    fn remove_where(&self, predicate: &mut dyn FnMut(&AtlasKey) -> bool) {
        self.state.lock().remove_where(predicate);
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.state.lock().texture_bytes(texture_id)
    }

    fn take_glyphs_invalidated(&self) -> bool {
        self.glyphs_invalidated.take()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AtlasBackend, AtlasTextureKind, DevicePixels, Size};

    use super::{FIRST_SIZE, Sprites};

    #[test]
    fn a_grown_texture_is_filled_again() {
        let mut sprites = Sprites::default();
        let size = Size {
            width: DevicePixels(FIRST_SIZE / 2),
            height: DevicePixels(FIRST_SIZE / 2),
        };
        let bytes = vec![7; (size.width.0 * size.height.0) as usize];
        let mut tiles = Vec::new();
        while sprites.size == FIRST_SIZE {
            sprites.uploads.clear();
            let tile = sprites.insert(AtlasTextureKind::Monochrome, false, size, &bytes);
            tiles.push(tile.expect("there is room"));
        }
        assert_eq!(sprites.uploads.len(), tiles.len());
        for tile in &tiles {
            let origin = tile.bounds.origin;
            let is_uploaded = sprites.uploads.iter().any(|upload| {
                (upload.area.left, upload.area.top)
                    == (origin.x.0.unsigned_abs(), origin.y.0.unsigned_abs())
            });
            assert!(is_uploaded, "{origin:?}");
        }
    }
}
