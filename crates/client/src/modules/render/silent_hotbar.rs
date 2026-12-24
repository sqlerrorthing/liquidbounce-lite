use module::{module, Module};
use crate::modules::render::LookFrom;
use crate::Rotation;

#[module(
    category = Render,
    name = "SilentHotbar",
)]
#[derive(Debug)]
pub struct SilentHotbar {
    #[config(default = true)]
    pub no_cooldown_progress: bool,
}

impl Module for SilentHotbar {}