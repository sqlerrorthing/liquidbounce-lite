//! Mixins for `net.minecraft.world.entity.player`.

mod inventory;
#[allow(clippy::module_inception)] // the class `Player` of the package `player`
mod player;
mod simulated_player;

pub use inventory::InventoryMixin;
pub use player::PlayerMixin;
pub use simulated_player::SimulatedPlayerMixin;
