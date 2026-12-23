//! Mixins for `net.minecraft.client.renderer.blockentity`.

mod beacon_renderer;
mod enchant_table_renderer;
mod spawner_renderer;

pub use beacon_renderer::BeaconRendererMixin;
pub use enchant_table_renderer::EnchantTableRendererMixin;
pub use spawner_renderer::SpawnerRendererMixin;
