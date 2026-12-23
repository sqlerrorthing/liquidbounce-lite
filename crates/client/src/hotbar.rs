//! Using another hotbar slot than the one the user selected; LiquidBounce's
//! `SilentHotbar`.

use std::any::TypeId;
use std::sync::Arc;

use parking_lot::Mutex;

#[derive(Debug, Clone, Copy)]
struct Selection {
    slot: usize,
    ticks_left: u32,
    requester: TypeId,
}

/// The hotbar slot that the player uses for the server, while the hotbar on the screen
/// keeps showing the user's choice.
///
/// A handle: clones are the same hotbar. Every [`Client`](crate::Client) has
/// [one](crate::Client::hotbar), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct SilentHotbar(Arc<Mutex<Option<Selection>>>);

impl SilentHotbar {
    /// Selects a slot for the rest of this tick and `ticks` more, for the module `R`. The
    /// last one to select wins.
    ///
    /// # Panics
    /// If `slot` is not one of the 9 in the hotbar.
    pub fn select<R: 'static>(&self, slot: usize, ticks: u32) {
        assert!(slot < 9, "{slot} is not a hotbar slot");
        *self.0.lock() = Some(Selection {
            slot,
            ticks_left: ticks,
            requester: TypeId::of::<R>(),
        });
    }

    /// Goes back to the slot that the user selected.
    pub fn reset(&self) {
        *self.0.lock() = None;
    }

    /// Goes back to the slot that the user selected, if `R` was the last one to select.
    pub fn release<R: 'static>(&self) {
        let mut selection = self.0.lock();
        *selection = selection.filter(|selection| selection.requester != TypeId::of::<R>());
    }

    /// The slot that is used instead of the user's, if any.
    pub fn slot(&self) -> Option<usize> {
        self.0.lock().map(|selection| selection.slot)
    }

    pub(crate) fn tick(&self) {
        let mut selection = self.0.lock();
        *selection = selection.and_then(|selection| {
            Some(Selection {
                ticks_left: selection.ticks_left.checked_sub(1)?,
                ..selection
            })
        });
    }
}
