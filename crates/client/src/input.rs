//! What the user did with the mouse and the keys lately; LiquidBounce's `InputTracker`.

mod binds;
mod keys;

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

pub(crate) use binds::Binds;
pub use keys::{button_changed, is_held, is_key_held, mapped_button};

#[derive(Debug, Default)]
struct State {
    attack_pressed: Option<Instant>,
    mouse_moved: Option<Instant>,
}

/// Remembers when the user did something.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::input), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct InputTracker(Arc<Mutex<State>>);

impl InputTracker {
    /// Whether the user pressed the key that attacks at most so long ago.
    pub fn pressed_attack_within(&self, time: Duration) -> bool {
        is_within(self.0.lock().attack_pressed, time)
    }

    /// Whether the user turned the player with the mouse at most so long ago.
    pub fn moved_mouse_within(&self, time: Duration) -> bool {
        is_within(self.0.lock().mouse_moved, time)
    }

    /// Called by the game when the key that attacks goes down, whatever is on the screen.
    pub fn attack_pressed(&self) {
        self.0.lock().attack_pressed = Some(Instant::now());
    }

    /// Called by the game when the mouse turns the player.
    pub fn mouse_moved(&self) {
        self.0.lock().mouse_moved = Some(Instant::now());
    }
}

fn is_within(last: Option<Instant>, time: Duration) -> bool {
    last.is_some_and(|last| last.elapsed() <= time)
}
