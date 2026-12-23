//! The settings of [`Chams`]. The game's side draws it.

mod image;
mod style;

use configuration::{Color, Config, Modes, Toggleable};
use module::{Module, module};

use crate::target::VisualTargets;

pub use image::{Filtering, Image, Mapping, Offset, Repeat};
pub use style::{
    Aura, Chromatic, Effect, Halftone, Hologram, Neon, Outline, Rainbow, Ripple, Smooth, Style,
};

/// LiquidBounce's blue.
const LIQUID_BOUNCE: Color = Color::rgb(0x46, 0x77, 0xFF);

/// Draws an effect where an entity is behind something.
#[derive(Config, Debug)]
pub struct Shader {
    #[config(default = LIQUID_BOUNCE)]
    pub color: Color,
    pub style: Modes<Style>,
}

#[derive(Config, Debug)]
pub enum ChamsMode {
    /// Entities look the same as always.
    Normal,
    Image(Image),
    Shader(Shader),
}

/// Lets you see entities through walls.
#[module(category = Render)]
#[derive(Debug)]
pub struct Chams {
    pub mode: Modes<ChamsMode>,
    /// Entities for this module only, instead of those in `Targets`.
    pub custom_targets: Toggleable<VisualTargets>,
}

impl Module for Chams {}
