//! Glyphs, icons and images, one buffer each.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use gpui::{
    AtlasBackend, AtlasInvalidationFlag, AtlasKey, AtlasState, AtlasTextureId, AtlasTextureKind,
    AtlasTile, Bounds, DevicePixels, PlatformAtlas, Point, Size, TileId,
};
use parking_lot::Mutex;

pub(super) struct Sprite {
    pub(super) width: usize,
    pub(super) height: usize,
    /// One byte of coverage for a monochrome sprite, else blue, green, red and alpha.
    pub(super) bytes: Vec<u8>,
}

#[derive(Default)]
struct Sprites {
    last_id: u32,
    sprites: HashMap<AtlasTextureId, Arc<Sprite>>,
}

impl AtlasBackend for Sprites {
    fn insert(
        &mut self,
        kind: AtlasTextureKind,
        _: bool,
        size: Size<DevicePixels>,
        bytes: &[u8],
    ) -> Result<AtlasTile> {
        self.last_id += 1;
        let texture_id = AtlasTextureId {
            index: self.last_id,
            kind,
        };
        let sprite = Sprite {
            width: usize::try_from(size.width.0)?,
            height: usize::try_from(size.height.0)?,
            bytes: bytes.to_vec(),
        };
        self.sprites.insert(texture_id, Arc::new(sprite));
        Ok(AtlasTile {
            texture_id,
            tile_id: TileId(self.last_id),
            padding: 0,
            bounds: Bounds {
                origin: Point::default(),
                size,
            },
        })
    }

    fn remove(&mut self, tile: AtlasTile) {
        self.sprites.remove(&tile.texture_id);
    }

    fn texture_bytes(&self, texture_id: AtlasTextureId) -> usize {
        self.sprites
            .get(&texture_id)
            .map_or(0, |sprite| sprite.bytes.len())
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
    pub(super) fn sprite(&self, tile: &AtlasTile) -> Option<Arc<Sprite>> {
        self.state
            .lock()
            .backend
            .sprites
            .get(&tile.texture_id)
            .cloned()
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
