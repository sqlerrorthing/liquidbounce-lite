//! Chooses whom to fight first.

use std::cmp::Ordering;

use configuration::{Config, OrderedChoice, Toggleable};
use module::ModuleManager;

use super::{CombatTargets, TargetCategory};
use crate::PlayerView;
use crate::modules::client::Targets;
use crate::world::{Entity, LocalPlayer};

/// Who comes first.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPriority {
    /// Players, then hostile mobs, then the rest.
    Type,
    /// The one with the least health.
    #[config(default)]
    Health,
    /// The closest one.
    Distance,
    /// The one closest to the crosshair.
    Direction,
    /// The one that was hurt the longest time ago.
    HurtTime,
    /// The oldest one.
    Age,
}

impl TargetPriority {
    fn compare(self, player: &LocalPlayer, a: &Entity, b: &Entity) -> Ordering {
        let compare =
            |key: fn(&LocalPlayer, &Entity) -> f64| key(player, a).total_cmp(&key(player, b));
        match self {
            Self::Type => rank(a).cmp(&rank(b)),
            Self::Health => a.health().total_cmp(&b.health()),
            Self::Distance => compare(distance_squared),
            Self::Direction => compare(crosshair_cos).reverse(),
            Self::HurtTime => a.hurt_time().cmp(&b.hurt_time()),
            Self::Age => b.age().cmp(&a.age()),
        }
    }
}

fn rank(entity: &Entity) -> u8 {
    match entity.category() {
        Some(TargetCategory::Players) => 0,
        Some(TargetCategory::Hostile) => 1,
        _ => 2,
    }
}

/// The square of the distance from the eyes of the player to the hitbox.
pub fn distance_squared(player: &LocalPlayer, entity: &Entity) -> f64 {
    entity.hitbox().distance_squared(player.eyes())
}

/// The cosine of the angle between the hitbox and what the user looks at.
fn crosshair_cos(player: &LocalPlayer, entity: &Entity) -> f64 {
    let PlayerView { eyes, rotation } = player.view();
    entity.hitbox().cos_to(eyes, rotation.direction_vector())
}

/// Which of the entities to fight, and in what order; LiquidBounce's `TargetSelector`. Make
/// it a field of the module.
#[derive(Config, Debug)]
pub struct TargetSelector {
    /// How far from the crosshair they may be.
    #[config(range = 0.0..=180.0, default = 180.0, suffix = "°")]
    pub fov: f32,
    /// Skips those that were hurt less than so many ticks ago, counted down from 10.
    #[config(range = 0..=10, default = 10)]
    pub hurt_time: u32,
    #[config(
        not_empty,
        default = [TargetPriority::Type, TargetPriority::Health].into_iter().collect()
    )]
    pub priority: OrderedChoice<TargetPriority>,
    /// Entities for this module only, instead of those in `Targets`.
    pub custom_targets: Toggleable<CombatTargets>,
}

impl TargetSelector {
    /// Whether the user wants to fight such an entity.
    pub fn fights(&self, entity: &Entity, modules: &ModuleManager) -> bool {
        if self.custom_targets.enabled {
            return self.custom_targets.inner.contains(entity);
        }
        modules.is_running_and(|targets: &Targets| targets.combat.contains(entity))
    }

    /// The entities to fight, the most important one first.
    pub fn select<'a>(
        &self,
        player: &LocalPlayer,
        entities: impl IntoIterator<Item = &'a Entity>,
        modules: &ModuleManager,
    ) -> Vec<&'a Entity> {
        let min_cos = f64::from(self.fov).to_radians().cos();
        let mut targets: Vec<_> = entities
            .into_iter()
            .filter(|entity| {
                entity.hurt_time() <= self.hurt_time
                    && self.fights(entity, modules)
                    && (self.fov >= 180.0 || min_cos <= crosshair_cos(player, entity))
            })
            .collect();
        targets.sort_by(|a, b| {
            self.priority
                .iter()
                .map(|priority| priority.compare(player, a, b))
                .find(|ordering| ordering.is_ne())
                .unwrap_or(Ordering::Equal)
        });
        targets
    }
}
