use configuration::{Config, MultiChoice};
use module::{Module, module};

/// A part of the player's model.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyPart {
    Head,
    Body,
}

/// Shows where the server sees you look, on your own model.
#[module(category = Render, not_activatable)]
#[derive(Debug)]
pub struct Rotations {
    /// The parts of the model that turn with the rotation.
    #[config(default = [BodyPart::Head, BodyPart::Body].into_iter().collect())]
    pub body_part: MultiChoice<BodyPart>,
}

impl Module for Rotations {}

impl Rotations {
    pub fn turns(&self, part: BodyPart) -> bool {
        self.body_part.contains(&part)
    }
}
