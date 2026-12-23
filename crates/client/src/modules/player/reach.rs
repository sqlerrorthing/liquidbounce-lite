use configuration::Config;
use module::{Module, module};

/// How far away the player hits entities; LiquidBounce's `RangeValueGroup`.
#[derive(Config, Debug, Clone, Copy, PartialEq)]
pub struct EntityRange {
    #[config(range = 0.0..=5.0, default = 1.0, suffix = "blocks")]
    pub range_increase: f32,
    /// The range for entities behind walls, at most the one for the others.
    #[config(range = 0.0..=8.0, suffix = "blocks")]
    pub through_walls_range: f32,
}

/// Lets you reach further.
#[module(category = Player)]
#[derive(Debug)]
pub struct Reach {
    pub entity: EntityRange,
    #[config(range = 0.0..=64.0, default = 0.5, suffix = "blocks")]
    pub block_range_increase: f32,
}

impl Module for Reach {}
