//! Mixins for `net.minecraft.client.renderer.fog.environment`.

mod lava_fog_environment;
mod mob_effect_fog_environment;
mod powdered_snow_fog_environment;
mod water_fog_environment;

pub use lava_fog_environment::LavaFogEnvironmentMixin;
pub use mob_effect_fog_environment::MobEffectFogEnvironmentMixin;
pub use powdered_snow_fog_environment::PowderedSnowFogEnvironmentMixin;
pub use water_fog_environment::WaterFogEnvironmentMixin;
