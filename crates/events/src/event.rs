/// Marker for types that can be posted on an [`EventBus`](crate::EventBus).
///
/// Use `#[derive(Event)]` rather than implementing it by hand.
pub trait Event: 'static {}

/// An event whose default action can be cancelled by a handler.
///
/// Handlers that run after a cancellation still see the event (as in LiquidBounce),
/// so they can check [`is_cancelled`](Cancellable::is_cancelled) themselves.
pub trait Cancellable: Event {
    fn is_cancelled(&self) -> bool;

    fn set_cancelled(&mut self, cancelled: bool);

    fn cancel(&mut self) {
        self.set_cancelled(true);
    }
}
