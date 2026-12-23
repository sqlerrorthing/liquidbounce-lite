//! Mixins for `net.minecraft.world.entity`.

#[allow(clippy::module_inception)] // the class `Entity` of the package `entity`
mod entity;
mod living_entity;
mod player;
pub mod projectile;

pub use entity::EntityMixin;
pub use living_entity::LivingEntityMixin;
pub use player::PlayerMixin;
