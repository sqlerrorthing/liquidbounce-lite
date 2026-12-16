use crate::Subscriber;

/// Something that owns event handlers.
///
/// Register it with [`EventBus::register`](crate::EventBus::register); the bus calls
/// [`subscribe`](EventListener::subscribe) once to collect its handlers.
pub trait EventListener: Send + 'static {
    /// Whether the handlers of this listener (and of its children) run right now.
    ///
    /// LiquidBounce's `running`: a module returns whether it is enabled, a toggleable
    /// group whether its `enabled` value is set.
    fn running(&self) -> bool {
        true
    }

    /// Declares the handlers of this listener and subscribes its children.
    fn subscribe(sub: &mut Subscriber<'_, Self>)
    where
        Self: Sized,
    {
        let _ = sub;
    }
}
