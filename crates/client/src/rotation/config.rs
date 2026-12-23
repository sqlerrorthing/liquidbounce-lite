use std::sync::Arc;

use configuration::{Config, Modes, Toggleable};

use super::smooth::{AngleSmooth, CombatAngleSmooth, Smoother};
use super::{
    Fail, MovementCorrection, RotationManager, RotationProcessor, RotationTarget, ShortStop,
};
use crate::Rotation;

/// How a module turns: the settings of LiquidBounce's `RotationsValueGroup`. Make it a
/// field of the module, and its [targets](Self::target) follow the user's choice.
#[derive(Config, Debug)]
pub struct RotationConfig {
    pub angle_smooth: Modes<AngleSmooth>,
    pub movement_correction: MovementCorrection,
    /// When turning back, how close to the camera to stop.
    #[config(range = 1.0..=180.0, default = 2.0, suffix = "°")]
    pub reset_threshold: f32,
    /// For how long to keep aiming once there is nothing to aim at.
    #[config(range = 1..=30, default = 5, suffix = "ticks")]
    pub ticks_until_reset: u32,
}

/// [`RotationConfig`] for modules that aim at entities, with more ways to look human;
/// LiquidBounce's `RotationsValueGroup` with `combatSpecific`.
#[derive(Config, Debug)]
pub struct CombatRotationConfig {
    pub angle_smooth: Modes<CombatAngleSmooth>,
    pub short_stop: Toggleable<ShortStop>,
    pub fail: Toggleable<Fail>,
    pub movement_correction: MovementCorrection,
    /// When turning back, how close to the camera to stop.
    #[config(range = 1.0..=180.0, default = 2.0, suffix = "°")]
    pub reset_threshold: f32,
    /// For how long to keep aiming once there is nothing to aim at.
    #[config(range = 1..=30, default = 5, suffix = "ticks")]
    pub ticks_until_reset: u32,
}

impl RotationConfig {
    /// Settings with another default for the movement correction:
    /// `#[config(default = RotationConfig::with_correction(MovementCorrection::Off))]`.
    pub fn with_correction(movement_correction: MovementCorrection) -> Self {
        Self {
            movement_correction,
            ..Self::default()
        }
    }

    /// A target to look at `rotation`, the way the user wants.
    pub fn target(&self, rotation: Rotation) -> RotationTarget {
        RotationTarget {
            processors: vec![Arc::new(self.angle_smooth.get().clone())],
            ticks_until_reset: self.ticks_until_reset,
            reset_threshold: self.reset_threshold,
            movement_correction: self.movement_correction,
            ..RotationTarget::new(rotation)
        }
    }

    /// How many ticks before it is needed to request `rotation`, to be there in time.
    pub fn ticks_to(&self, rotation: Rotation, rotations: &RotationManager) -> u32 {
        let cx = rotations.context();
        self.angle_smooth.get().ticks(&cx, cx.server, rotation)
    }
}

impl CombatRotationConfig {
    /// [`RotationConfig::with_correction`].
    pub fn with_correction(movement_correction: MovementCorrection) -> Self {
        Self {
            movement_correction,
            ..Self::default()
        }
    }

    /// A target to look at `rotation`, the way the user wants. Tell it the
    /// [entity](RotationTarget::entity) too.
    pub fn target(&self, rotation: Rotation) -> RotationTarget {
        let mut processors: Vec<Arc<dyn RotationProcessor>> =
            vec![Arc::new(self.angle_smooth.get().clone())];
        if self.fail.enabled {
            processors.push(Arc::new(self.fail.inner.clone()));
        }
        if self.short_stop.enabled {
            processors.push(Arc::new(self.short_stop.inner.clone()));
        }
        RotationTarget {
            processors,
            ticks_until_reset: self.ticks_until_reset,
            reset_threshold: self.reset_threshold,
            movement_correction: self.movement_correction,
            ..RotationTarget::new(rotation)
        }
    }

    /// [`RotationConfig::ticks_to`].
    pub fn ticks_to(&self, rotation: Rotation, rotations: &RotationManager) -> u32 {
        let cx = rotations.context();
        self.angle_smooth.get().ticks(&cx, cx.server, rotation)
    }
}
