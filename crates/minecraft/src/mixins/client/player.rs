//! Mixins for `net.minecraft.client.player`.

mod client_input;
mod keyboard_input;
mod local_player;
pub mod first_person_hands_and_items;

pub use client_input::ClientInputMixin;
pub use keyboard_input::KeyboardInputMixin;
pub use local_player::LocalPlayerMixin;
