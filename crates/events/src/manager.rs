use crate::{Event, EventData};

pub struct EventManager {
}

impl EventManager {
    pub fn emit<D: EventData>(&self, data: D) -> D::Owner {
        let event = <D::Owner as Event>::from_data(data);
        self.emit_event(event)
    }

    pub fn emit_event<E: Event>(&self, event: E) -> E {
        event
    }
}