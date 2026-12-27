//! Mixins for `net.minecraft.client.player`.

mod client_input;
pub mod first_person_hands_and_items;
mod keyboard_input;
mod local_player;

pub use client_input::ClientInputMixin;
pub use keyboard_input::KeyboardInputMixin;
pub use local_player::LocalPlayerMixin;
