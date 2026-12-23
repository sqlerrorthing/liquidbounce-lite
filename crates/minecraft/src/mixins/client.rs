//! Mixins for `net.minecraft.client`.

mod camera;
pub mod gui;
mod keyboard_handler;
mod minecraft;
mod mouse_handler;
pub mod multiplayer;
mod options;
pub mod player;
pub mod renderer;

pub use camera::CameraMixin;
pub use keyboard_handler::KeyboardHandlerMixin;
pub use minecraft::MinecraftMixin;
pub use mouse_handler::MouseHandlerMixin;
pub use options::OptionsMixin;
