//! Mixins for `net.minecraft.client.renderer.entity.layers`.

mod custom_head_layer;
mod humanoid_armor_layer;

pub use custom_head_layer::CustomHeadLayerMixin;
pub use humanoid_armor_layer::HumanoidArmorLayerMixin;
