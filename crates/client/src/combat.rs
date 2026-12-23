//! What modules have to agree on about fighting; LiquidBounce's `CombatManager`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// How long a fight goes on after an attack.
const COMBAT_TICKS: u32 = 40;

#[derive(Debug, Default)]
struct State {
    /// The ticks left without attacks.
    pause: AtomicU32,
    /// The ticks left of a fight.
    combat: AtomicU32,
}

/// Knows when the player fights, and stops attacks for a while, for modules that need the
/// player's hands.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::combat), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct CombatManager(Arc<State>);

impl CombatManager {
    /// Stops attacks until `ticks` more ticks have started, or longer if someone else
    /// wants that.
    pub fn pause_for_at_least(&self, ticks: u32) {
        self.0.pause.fetch_max(ticks, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.0.pause.load(Ordering::Relaxed) > 0
    }

    /// Called by the game when the player attacks a
    /// [target](crate::modules::client::Targets::combat).
    pub fn attacked(&self) {
        self.0.combat.store(COMBAT_TICKS, Ordering::Relaxed);
    }

    /// Whether the player fights.
    pub fn is_in_combat(&self) -> bool {
        self.0.combat.load(Ordering::Relaxed) > 0
    }

    pub(crate) fn tick(&self) {
        for ticks in [&self.0.pause, &self.0.combat] {
            let left = ticks.load(Ordering::Relaxed);
            ticks.store(left.saturating_sub(1), Ordering::Relaxed);
        }
    }

    pub(crate) fn reset(&self) {
        self.0.pause.store(0, Ordering::Relaxed);
        self.0.combat.store(0, Ordering::Relaxed);
    }
}
