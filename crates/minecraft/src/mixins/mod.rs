//! Patches of the game, one module per target class. The hooks are LiquidBounce's.

mod click_gui_screen;
mod client_input;
mod food_data;
mod keyboard_handler;
mod keyboard_input;
mod living_entity;
mod local_player;
mod minecraft;
mod mouse_handler;
mod player;

pub use click_gui_screen::ClickGuiScreenMixin;
pub use client_input::ClientInputMixin;
pub use food_data::FoodDataMixin;
pub use keyboard_handler::KeyboardHandlerMixin;
pub use keyboard_input::KeyboardInputMixin;
pub use living_entity::LivingEntityMixin;
pub use local_player::LocalPlayerMixin;
pub use minecraft::MinecraftMixin;
pub use mouse_handler::MouseHandlerMixin;
pub use player::PlayerMixin;
