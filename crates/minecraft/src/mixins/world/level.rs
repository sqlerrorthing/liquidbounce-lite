//! Mixins for `net.minecraft.world.level`.

pub mod block;
#[allow(clippy::module_inception)] // the class `Level` of the package `level`
mod level;
pub mod lighting;

pub use level::LevelMixin;
