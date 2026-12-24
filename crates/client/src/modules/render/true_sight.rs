use configuration::{Color, Config, MultiChoice};
use module::{Module, module};

/// What [`TrueSight`] shows.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Barriers,
    Lights,
    Entities,
}

/// Shows what the game hides: invisible entities, barriers and light blocks.
#[module(
    category = Render,
    name = "TrueSight",
)]
#[derive(Debug)]
pub struct TrueSight {
    #[config(default = MultiChoice::all())]
    pub sight: MultiChoice<Sight>,
    /// The color of invisible entities.
    #[config(default = Color::rgba(255, 255, 255, 100))]
    pub entity_color: Color,
    /// The color of what they have over their model, like the wool of a sheep.
    #[config(default = Color::rgba(255, 255, 255, 120))]
    pub entity_feature_layer_color: Color,
}

impl Module for TrueSight {}
