//! Patches of the game, one module per target class. The hooks are LiquidBounce's.

mod client_input;
mod food_data;
mod keyboard_input;
mod living_entity;
mod local_player;
mod player;

pub use client_input::ClientInputMixin;
pub use food_data::FoodDataMixin;
pub use keyboard_input::KeyboardInputMixin;
pub use living_entity::LivingEntityMixin;
pub use local_player::LocalPlayerMixin;
pub use player::PlayerMixin;
