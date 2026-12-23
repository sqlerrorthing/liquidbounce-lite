//! Mixins for `net.minecraft.client.gui`.

mod click_gui_screen;
pub mod components;
mod hud;
pub mod screens;

pub use click_gui_screen::ClickGuiScreenMixin;
pub use hud::HudMixin;
