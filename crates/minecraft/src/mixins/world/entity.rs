//! Mixins for `net.minecraft.world.entity`.

#[allow(clippy::module_inception)] // the class `Entity` of the package `entity`
mod entity;
mod entity_fluid_interaction;
mod living_entity;
pub mod player;
pub mod projectile;

pub use entity::EntityMixin;
pub use entity_fluid_interaction::EntityFluidInteractionMixin;
pub use living_entity::LivingEntityMixin;
