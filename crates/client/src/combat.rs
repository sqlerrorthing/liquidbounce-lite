//! What modules have to agree on about fighting; LiquidBounce's `CombatManager`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Stops attacks for a while, for modules that need the player's hands.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::combat), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct CombatManager(Arc<AtomicU32>);

impl CombatManager {
    /// Stops attacks until `ticks` more ticks have started, or longer if someone else
    /// wants that.
    pub fn pause_for_at_least(&self, ticks: u32) {
        self.0.fetch_max(ticks, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.0.load(Ordering::Relaxed) > 0
    }

    pub(crate) fn tick(&self) {
        let left = self.0.load(Ordering::Relaxed);
        self.0.store(left.saturating_sub(1), Ordering::Relaxed);
    }

    pub(crate) fn reset(&self) {
        self.0.store(0, Ordering::Relaxed);
    }
}
