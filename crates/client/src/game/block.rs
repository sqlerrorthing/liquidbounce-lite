use std::collections::BTreeMap;

use smol_str::SmolStr;

use super::{Block, Direction};
use crate::DVec3;

/// Where a click hits a block; the game's `BlockHitResult`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    pub block: [i32; 3],
    pub side: Direction,
    /// The point in the world.
    pub location: DVec3,
    /// Whether the player's head is in the block.
    pub inside: bool,
    /// Whether it is the world border instead of a block.
    pub world_border: bool,
}

/// A block and its properties, like `facing`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockState {
    pub block: Block,
    /// All that the block has. Those that are left out get their default.
    pub properties: BTreeMap<SmolStr, SmolStr>,
}

impl BlockState {
    pub fn get(&self, property: &str) -> Option<&str> {
        self.properties.get(property).map(SmolStr::as_str)
    }
}

impl From<Block> for BlockState {
    /// The default state.
    fn from(block: Block) -> Self {
        Self {
            block,
            properties: BTreeMap::new(),
        }
    }
}
