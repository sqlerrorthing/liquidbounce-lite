//! The speed of the game; LiquidBounce's `Timer`.

use std::sync::Arc;

use module::DynModule;
use parking_lot::Mutex;

use crate::request::{RequestHandler, RequestPriority};

/// How fast the game ticks for the player.
///
/// A handle: clones are the same timer. Every [`Client`](crate::Client) has
/// [one](crate::Client::timer), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct Timer(Arc<Mutex<RequestHandler<f32>>>);

impl Timer {
    /// Asks for a speed for `module`, 1 being the normal one, for the rest of this tick
    /// and `ticks` more. The most important request counts.
    pub fn request(
        &self,
        module: &Arc<dyn DynModule>,
        speed: f32,
        priority: RequestPriority,
        ticks: u32,
    ) {
        self.0.lock().request(module, priority, ticks + 1, speed);
    }

    pub fn speed(&self) -> f32 {
        self.0.lock().active().copied().unwrap_or(1.0)
    }

    pub(crate) fn tick(&self) {
        self.0.lock().tick();
    }

    pub(crate) fn reset(&self) {
        self.0.lock().clear();
    }
}
