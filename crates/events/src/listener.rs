use crate::{EventBus, Subscriber};

/// Something that owns event handlers.
///
/// Register it with [`EventBus::register`](crate::EventBus::register); the bus calls
/// [`subscribe`](EventListener::subscribe) once to collect its handlers.
///
/// # Parents
///
/// A listener subscribed as a child ([`Subscriber::child`]) has the listener it was
/// subscribed through as its parent. It runs only while its own [`running`] returns
/// `true` *and* its parent runs, all the way up to the root; LiquidBounce's
/// `parent()?.running`. There is no back-pointer: the bus resolves the path on every
/// dispatch, so the parent always owns the child.
///
/// [`running`]: EventListener::running
pub trait EventListener: Send + Sync + 'static {
    /// Whether the handlers of this listener (and of its children) run right now.
    ///
    /// LiquidBounce's `running`: a module returns whether it is enabled, a toggleable
    /// group whether its `enabled` value is set.
    ///
    /// `bus` is there for its [shared](EventBus::shared) values. This is asked for every
    /// event, while the listener is locked, so it has to be quick.
    fn running(&self, bus: &EventBus) -> bool {
        let _ = bus;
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

/// Plain data has no hooks: these impls let any value be a child listener (a field of a
/// config struct, say) without special-casing.
macro_rules! no_hooks {
    ($($ty:ty),* $(,)?) => {$(
        impl EventListener for $ty {}
    )*};
}

no_hooks!(
    (),
    bool,
    char,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    f32,
    f64,
    String,
    &'static str,
);

impl<T: Send + Sync + 'static> EventListener for Vec<T> {}

impl<T: Send + Sync + 'static> EventListener for std::ops::RangeInclusive<T> {}

impl<T: Send + Sync + 'static> EventListener for Option<T> {}

/// Hooks declared with [`#[handlers]`](macro@crate::handlers) on an impl block.
///
/// `#[derive(Config)]` (and `#[module]`) subscribe them on their own. A hand-written
/// [`EventListener`] calls [`subscribe_handlers`](Handlers::subscribe_handlers) from its
/// `subscribe`.
pub trait Handlers: Sized {
    fn subscribe_handlers(sub: &mut Subscriber<'_, Self>);
}

#[doc(hidden)]
pub mod probe {
    //! Autoref specialization: subscribes `#[handlers]` if a type has them.
    use std::marker::PhantomData;

    use super::Handlers;
    use crate::Subscriber;

    #[derive(Debug)]
    pub struct Probe<T>(pub PhantomData<T>);

    pub trait ViaHandlers<T> {
        fn subscribe_handlers(&self, sub: &mut Subscriber<'_, T>);
    }

    impl<T: Handlers + Send + 'static> ViaHandlers<T> for Probe<T> {
        fn subscribe_handlers(&self, sub: &mut Subscriber<'_, T>) {
            T::subscribe_handlers(sub);
        }
    }

    pub trait ViaNothing<T> {
        fn subscribe_handlers(&self, _: &mut Subscriber<'_, T>) {}
    }

    impl<T> ViaNothing<T> for &Probe<T> {}
}
