//! Mixins for `net.minecraft.world.entity`.

mod living_entity;
mod player;

pub use living_entity::LivingEntityMixin;
pub use player::PlayerMixin;
