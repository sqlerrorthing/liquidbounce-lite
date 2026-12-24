use configuration::{Color, Config, MultiChoice};
use module::{Module, module};

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    Barriers,
    Lights,
    Entities,
}

#[module(
    category = Render,
    name = "TrueSight",
)]
#[derive(Debug)]
pub struct TrueSight {
    #[config(default = MultiChoice::all())]
    pub sight: MultiChoice<Sight>,
    #[config(default = Color::rgba(255, 255, 255, 100))]
    pub entity_color: Color,
    #[config(default = Color::rgba(255, 255, 255, 120))]
    pub entity_feature_color: Color,
}

impl Module for TrueSight {}
