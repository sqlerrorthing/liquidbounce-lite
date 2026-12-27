//! Which entities modules care about; LiquidBounce's `Targets`.

pub mod renderer;
mod selector;

use configuration::{Config, MultiChoice};

use crate::modules::client::Targets;
use crate::modules::render::{FreeCam, FreeLook};
use crate::world::{Entity, LocalPlayer};
use crate::{Client, registry};

pub use renderer::TargetRenderer;
pub use selector::{TargetPriority, TargetSelector, distance_squared};

/// The kinds of entities.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCategory {
    Players,
    Hostile,
    Angerable,
    WaterCreature,
    Passive,
    ArmorStand,
}

/// Entities that are only shown if that is allowed.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualAllow {
    /// You, when you see yourself.
    #[config(name = "Self")]
    Own,
    Invisible,
    Dead,
    Sleeping,
}

/// Entities that are only attacked if that is allowed.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatAllow {
    Invisible,
    Dead,
    Sleeping,
}

/// The entities that modules show.
#[derive(Config, Debug, Clone, PartialEq, Eq)]
pub struct VisualTargets {
    #[config(default = default_categories())]
    pub entities: MultiChoice<TargetCategory>,
    /// More entities by their type, like `cow`.
    pub entity_types: Vec<String>,
    #[config(default = VisualAllow::Invisible.into())]
    pub allow: MultiChoice<VisualAllow>,
}

/// The entities that modules fight.
#[derive(Config, Debug, Clone, PartialEq, Eq)]
pub struct CombatTargets {
    #[config(default = default_categories())]
    pub entities: MultiChoice<TargetCategory>,
    /// More entities by their type, like `cow`.
    pub entity_types: Vec<String>,
    #[config(default = CombatAllow::Invisible.into())]
    pub allow: MultiChoice<CombatAllow>,
}

fn default_categories() -> MultiChoice<TargetCategory> {
    TargetCategory::Players
        | TargetCategory::Hostile
        | TargetCategory::Angerable
        | TargetCategory::WaterCreature
}

impl VisualTargets {
    pub fn contains(&self, entity: &Entity) -> bool {
        let allows = |option| self.allow.contains(option);
        if entity.is_own() {
            return allows(VisualAllow::Own) && sees_own_body();
        }
        entity.is_living()
            && (allows(VisualAllow::Dead) || entity.is_alive())
            && (allows(VisualAllow::Invisible) || !entity.is_invisible())
            && (allows(VisualAllow::Sleeping) || !is_sleeping_player(entity))
            && is_listed(entity, &self.entities, &self.entity_types)
    }
}

impl CombatTargets {
    pub fn contains(&self, entity: &Entity) -> bool {
        let allows = |option| self.allow.contains(option);
        !entity.is_own()
            && entity.is_living()
            && (allows(CombatAllow::Dead) || entity.is_alive())
            && (allows(CombatAllow::Invisible) || !entity.is_invisible())
            && (allows(CombatAllow::Sleeping) || !is_sleeping_player(entity))
            && is_listed(entity, &self.entities, &self.entity_types)
            && entity.is_attackable()
    }
}

/// Whether modules that fight would fight this entity.
pub fn is_enemy(entity: &Entity) -> bool {
    let modules = Client::get().modules();
    modules.is_running_and(|targets: &Targets| targets.combat.contains(entity))
}

fn is_sleeping_player(entity: &Entity) -> bool {
    entity.is_player() && entity.is_sleeping()
}

/// Whether the user sees the own body: not in first person, unless the camera is elsewhere.
fn sees_own_body() -> bool {
    let modules = Client::get().modules();
    let looks_freely = || {
        let free_look = modules.get::<FreeLook>()?;
        free_look.read()?.rotation()
    };
    LocalPlayer::get().is_some_and(|player| !player.is_in_first_person())
        || modules.is_running_and(|free_cam: &FreeCam| free_cam.camera().is_some())
        || looks_freely().is_some()
}

fn is_listed(entity: &Entity, categories: &MultiChoice<TargetCategory>, types: &[String]) -> bool {
    let category = entity.category();
    category.is_some_and(|category| categories.contains(category))
        || !types.is_empty() && registry::lists(types, &entity.kind())
}
