//! Mixins for `net.minecraft.client`.

pub mod gui;
mod keyboard_handler;
mod minecraft;
mod mouse_handler;
mod options;
pub mod player;

pub use keyboard_handler::KeyboardHandlerMixin;
pub use minecraft::MinecraftMixin;
pub use mouse_handler::MouseHandlerMixin;
pub use options::OptionsMixin;
