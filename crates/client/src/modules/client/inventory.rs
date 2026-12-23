use std::time::Duration;

use module::{Module, module};

use crate::inventory::InventorySettings;

/// How clicks in the inventory deal with a server that answers late, or puts the items back.
#[module(category = Client, not_activatable)]
#[derive(Debug)]
pub struct Inventory {
    /// How long the server gets to answer: to open a container, to put a clicked item back,
    /// or to take that back again. Clicks wait this long wherever an answer may still change
    /// what they act on.
    #[config(range = 50..=2000, default = 400, suffix = "ms")]
    pub response_time: u32,
    /// How often the server may put an item back before it is left alone until the next
    /// world.
    #[config(range = 1..=10, default = 3)]
    pub lock_after_rejections: u32,
}

impl Module for Inventory {}

impl Inventory {
    pub fn settings(&self) -> InventorySettings {
        InventorySettings {
            response_time: Duration::from_millis(self.response_time.into()),
            lock_after_rejections: self.lock_after_rejections,
        }
    }
}
