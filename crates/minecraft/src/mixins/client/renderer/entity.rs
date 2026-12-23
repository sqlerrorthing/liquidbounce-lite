//! Mixins for `net.minecraft.client.renderer.entity`.

mod falling_block_renderer;
pub mod layers;
mod living_entity_renderer;

pub use falling_block_renderer::FallingBlockRendererMixin;
pub use living_entity_renderer::LivingEntityRendererMixin;
