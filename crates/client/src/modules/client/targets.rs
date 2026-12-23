use module::{Module, module};

use crate::target::{CombatTargets, VisualTargets};

/// The entities that modules care about, unless a module has its own.
#[module(category = Client, not_activatable)]
#[derive(Debug)]
pub struct Targets {
    /// What to fight.
    pub combat: CombatTargets,
    /// What to show.
    pub visual: VisualTargets,
}

impl Module for Targets {}
