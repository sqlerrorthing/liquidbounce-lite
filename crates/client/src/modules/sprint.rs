use configuration::{Config, MultiChoice};
use module::{Module, handlers, module};

use crate::PlayerState;
use crate::event::{PlayerJumpEvent, SprintEvent, SprintSource};

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprintMode {
    /// Sprints where the game allows it: forwards.
    Legit,
    /// Sprints, and jumps with a boost, in every direction.
    Omnidirectional,
}

/// Conditions of the game that stop a sprint and can be ignored.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ignore {
    Blindness,
    Hunger,
    Collision,
}

/// When not to sprint.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopOn {
    Sneaking,
    UsingItem,
}

/// Sprints automatically.
#[module(category = Movement, enabled, tag = "mode")]
#[derive(Debug)]
pub struct Sprint {
    pub mode: SprintMode,
    pub ignore: MultiChoice<Ignore>,
    #[config(default = [StopOn::Sneaking, StopOn::UsingItem].into_iter().collect())]
    pub stop_on: MultiChoice<StopOn>,
}

impl Module for Sprint {}

#[handlers]
impl Sprint {
    #[on(priority = HIGHEST)]
    fn sprint(&mut self, event: &mut SprintEvent) {
        if event.player.input.is_moving()
            && matches!(
                event.source,
                SprintSource::Input | SprintSource::MovementTick
            )
        {
            event.sprint = true;
        }
    }

    /// Only the movement tick is prevented: a change of the input would give away that
    /// it is automated.
    #[on]
    fn prevent_sprint(&mut self, event: &mut SprintEvent) {
        if event.source == SprintSource::MovementTick && self.should_stop(&event.player) {
            event.sprint = false;
        }
    }

    /// Boosts the jump towards where the player moves.
    #[on]
    fn jump(&mut self, event: &mut PlayerJumpEvent) {
        if self.is_omnidirectional() {
            event.yaw = event.player.input.movement_yaw(event.yaw);
        }
    }
}

impl Sprint {
    pub fn is_omnidirectional(&self) -> bool {
        self.mode == SprintMode::Omnidirectional
    }

    pub fn ignores(&self, condition: Ignore) -> bool {
        self.ignore.contains(&condition)
    }

    fn should_stop(&self, player: &PlayerState) -> bool {
        self.stop_on.contains(&StopOn::UsingItem) && player.slowed_by_item
            || self.stop_on.contains(&StopOn::Sneaking) && player.sneaking
    }
}
