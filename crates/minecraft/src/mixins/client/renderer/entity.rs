//! Mixins for `net.minecraft.client.renderer.entity`.

mod entity_render_dispatcher;
mod falling_block_renderer;
pub mod layers;
mod living_entity_renderer;
pub mod player;
pub mod state;

pub use entity_render_dispatcher::EntityRenderDispatcherMixin;
pub use falling_block_renderer::FallingBlockRendererMixin;
pub use living_entity_renderer::LivingEntityRendererMixin;
