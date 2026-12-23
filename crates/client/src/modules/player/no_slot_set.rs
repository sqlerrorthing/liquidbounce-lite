use events::Cancellable;
use module::{Module, handlers, module};

use crate::event::ServerSlotEvent;

/// Prevents the server from selecting another hotbar slot.
#[module(category = Player)]
#[derive(Debug)]
pub struct NoSlotSet {}

impl Module for NoSlotSet {}

#[handlers]
impl NoSlotSet {
    #[on]
    fn keep_slot(&mut self, event: &mut ServerSlotEvent) {
        event.cancel();
    }
}
