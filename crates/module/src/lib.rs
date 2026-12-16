use events::EventListener;

pub trait Module: EventListener {
    fn is_enabled(&self) -> bool;

    fn on_enable(&mut self);

    fn on_disable(&mut self);
}