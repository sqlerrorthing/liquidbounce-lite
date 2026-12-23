//! Which entities modules care about; LiquidBounce's `Targets`.

pub mod renderer;
mod selector;

use configuration::{Choice, Config, MultiChoice};

use crate::registry;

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

/// What decides whether an entity is a target.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EntityStatus {
    /// The identifier of its type, like `minecraft:cow`.
    pub kind: String,
    /// `None` for what is no target of its own accord.
    pub category: Option<TargetCategory>,
    /// Whether this is the local player, or what the player rides on.
    pub own: bool,
    /// Whether the user sees the own body: not in first person.
    pub own_visible: bool,
    pub living: bool,
    pub alive: bool,
    pub invisible: bool,
    pub sleeping: bool,
    /// Whether the game lets players attack it, where it is.
    pub attackable: bool,
}

/// The entities that modules show.
#[derive(Config, Debug, Clone, PartialEq, Eq)]
pub struct VisualTargets {
    #[config(default = default_categories())]
    pub entities: MultiChoice<TargetCategory>,
    /// More entities by their type, like `cow`.
    pub entity_types: Vec<String>,
    #[config(default = [VisualAllow::Invisible].into_iter().collect())]
    pub allow: MultiChoice<VisualAllow>,
}

/// The entities that modules fight.
#[derive(Config, Debug, Clone, PartialEq, Eq)]
pub struct CombatTargets {
    #[config(default = default_categories())]
    pub entities: MultiChoice<TargetCategory>,
    /// More entities by their type, like `cow`.
    pub entity_types: Vec<String>,
    #[config(default = [CombatAllow::Invisible].into_iter().collect())]
    pub allow: MultiChoice<CombatAllow>,
}

fn default_categories() -> MultiChoice<TargetCategory> {
    [
        TargetCategory::Players,
        TargetCategory::Hostile,
        TargetCategory::Angerable,
        TargetCategory::WaterCreature,
    ]
    .into_iter()
    .collect()
}

impl VisualTargets {
    pub fn contains(&self, entity: &EntityStatus) -> bool {
        if entity.own {
            return self.allow.contains(&VisualAllow::Own) && entity.own_visible;
        }
        let allows = |option| self.allow.contains(&option);
        entity.living
            && (entity.alive || allows(VisualAllow::Dead))
            && (!entity.invisible || allows(VisualAllow::Invisible))
            && (!entity.sleeping || allows(VisualAllow::Sleeping))
            && is_listed(entity, &self.entities, &self.entity_types)
    }
}

impl CombatTargets {
    pub fn contains(&self, entity: &EntityStatus) -> bool {
        let allows = |option| self.allow.contains(&option);
        !entity.own
            && entity.living
            && entity.attackable
            && (entity.alive || allows(CombatAllow::Dead))
            && (!entity.invisible || allows(CombatAllow::Invisible))
            && (!entity.sleeping || allows(CombatAllow::Sleeping))
            && is_listed(entity, &self.entities, &self.entity_types)
    }
}

fn is_listed(
    entity: &EntityStatus,
    categories: &MultiChoice<TargetCategory>,
    types: &[String],
) -> bool {
    let category = entity.category;
    category.is_some_and(|category| categories.contains_index(category.selected()))
        || registry::lists(types, &entity.kind)
}
