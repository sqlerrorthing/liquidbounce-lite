use events::EventHandler;

pub trait Module: EventHandler {
    fn is_enabled(&self) -> bool;

    fn on_enable(&mut self);

    fn on_disable(&mut self);
}