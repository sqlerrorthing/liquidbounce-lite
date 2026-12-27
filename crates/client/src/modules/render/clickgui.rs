use configuration::Color;
use module::{Bind, Module, keys, module};

/// The menu with every module and its settings.
#[module(
    category = Render,
    name = "ClickGUI",
    bind = Bind::key(keys::RIGHT_SHIFT),
    hidden,
    disable_on_quit
)]
#[derive(Debug)]
pub struct ClickGui {
    /// The size of the menu.
    #[config(range = 0.5..=2.0, step = 0.05, default = 1.0, suffix = "x")]
    pub scale: f32,
    #[config(default = Color::rgb(70, 119, 255))]
    pub accent: Color,
    /// Blurs the game behind the menu.
    #[config(default = true)]
    pub blur: bool,
}

/// The game shows the menu for as long as the module is enabled.
impl Module for ClickGui {}
