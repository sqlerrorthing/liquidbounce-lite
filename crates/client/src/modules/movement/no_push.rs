use configuration::{Config, MultiChoice};
use events::Ctx;
use module::{Module, handlers, module};

use crate::DVec3;
use crate::action::{ActionCtx, PlayerAction};
use crate::event::PlayerUpdateEvent;

/// What can move the player.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushBy {
    Entities,
    Blocks,
    FishingRod,
    Liquids,
    /// Going down in a liquid.
    Sinking,
}

/// Protects you from being pushed around.
#[module(category = Movement)]
#[derive(Debug)]
pub struct NoPush {
    /// What does not push you.
    // LiquidBounce lists what still pushes since its commit 6ce2fd8a3, which replaced a
    // switch for each of them, but goes on to treat `Sinking` like before. These are the
    // meaning and the defaults of the switches.
    #[config(default = [PushBy::Entities, PushBy::Blocks].into_iter().collect())]
    pub no_push_by: MultiChoice<PushBy>,
}

impl Module for NoPush {}

#[handlers]
impl NoPush {
    #[on]
    fn stop_sinking(&mut self, event: &PlayerUpdateEvent, cx: &mut Ctx<'_, Self>) {
        let velocity = event.player.velocity;
        if self.prevents(PushBy::Sinking)
            && !event.keys.jump
            && !event.keys.sneak
            && event.player.in_liquid
            && velocity.y < 0.0
        {
            cx.act(PlayerAction::SetVelocity(DVec3 { y: 0.0, ..velocity }));
        }
    }
}

impl NoPush {
    pub fn prevents(&self, by: PushBy) -> bool {
        self.no_push_by.contains(&by)
    }
}
