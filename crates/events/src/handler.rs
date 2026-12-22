use std::fmt;
use std::marker::PhantomData;

use crate::{Ctx, Event, Priority};

/// A handler method on the listener itself, subscribed with
/// [`Subscriber::handler`](crate::Subscriber::handler).
///
/// ```
/// # use events::{Ctx, Event, Handler, Priority};
/// # #[derive(Event)] struct Tick;
/// struct KillAura { range: f32 }
///
/// impl Handler<Tick> for KillAura {
///     fn priority(&self) -> Priority { Priority::HIGH }
///
///     fn handle(&mut self, _tick: &mut Tick, _cx: &mut Ctx<'_, Self>) {
///         // attack something within self.range
///     }
/// }
/// ```
pub trait Handler<E: Event>: Send + Sized + 'static {
    /// Read once, when the handler is subscribed.
    fn priority(&self) -> Priority {
        Priority::NORMAL
    }

    fn handle(&mut self, event: &mut E, cx: &mut Ctx<'_, Self>);
}

/// The type-erased form every hook is stored as: something that handles `E` with
/// mutable access to the listener `T`.
///
/// Implement it for reusable handler objects; [`FnHandler`], [`Once`], [`Until`] and
/// [`Repeated`] are the built-in ones. Call [`Ctx::unsubscribe`] to remove the hook.
pub trait EventHandler<T, E>: Send + 'static {
    fn priority(&self) -> Priority {
        Priority::NORMAL
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>);
}

pub(crate) struct TraitHandler<E> {
    pub(crate) priority: Priority,
    pub(crate) _event: PhantomData<fn(&mut E)>,
}

impl<T: Handler<E>, E: Event> EventHandler<T, E> for TraitHandler<E> {
    fn priority(&self) -> Priority {
        self.priority
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>) {
        Handler::<E>::handle(this, event, cx);
    }
}

macro_rules! closure_handler {
    ($(#[$meta:meta])* $name:ident($fty:ty) { $($field:ident : $ty:ty),* }) => {
        $(#[$meta])*
        pub struct $name<E, F> {
            f: $fty,
            priority: Priority,
            $($field: $ty,)*
            _event: PhantomData<fn(&mut E)>,
        }

        impl<E, F> $name<E, F> {
            pub fn with_priority(mut self, priority: Priority) -> Self {
                self.priority = priority;
                self
            }
        }

        impl<E, F> fmt::Debug for $name<E, F> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($name))
                    .field("event", &std::any::type_name::<E>())
                    .field("priority", &self.priority)
                    $(.field(stringify!($field), &self.$field))*
                    .finish_non_exhaustive()
            }
        }
    };
}

closure_handler! {
    /// A closure handler that runs until it is unsubscribed.
    FnHandler(F) {}
}

impl<E, F> FnHandler<E, F> {
    pub fn new(f: F) -> Self {
        Self {
            f,
            priority: Priority::NORMAL,
            _event: PhantomData,
        }
    }
}

impl<T, E, F> EventHandler<T, E> for FnHandler<E, F>
where
    T: 'static,
    E: Event,
    F: FnMut(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
{
    fn priority(&self) -> Priority {
        self.priority
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>) {
        (self.f)(this, event, cx);
    }
}

closure_handler! {
    /// Handles the next `E` while the listener is running, then unsubscribes.
    Once(Option<F>) {}
}

impl<E, F> Once<E, F> {
    pub fn new(f: F) -> Self {
        Self {
            f: Some(f),
            priority: Priority::NORMAL,
            _event: PhantomData,
        }
    }
}

impl<T, E, F> EventHandler<T, E> for Once<E, F>
where
    T: 'static,
    E: Event,
    F: FnOnce(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
{
    fn priority(&self) -> Priority {
        self.priority
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>) {
        if let Some(f) = self.f.take() {
            f(this, event, cx);
        }
        cx.unsubscribe();
    }
}

closure_handler! {
    /// Handles `E` until the closure returns `true`.
    Until(F) {}
}

impl<E, F> Until<E, F> {
    pub fn new(f: F) -> Self {
        Self {
            f,
            priority: Priority::NORMAL,
            _event: PhantomData,
        }
    }
}

impl<T, E, F> EventHandler<T, E> for Until<E, F>
where
    T: 'static,
    E: Event,
    F: FnMut(&mut T, &mut E, &mut Ctx<'_, T>) -> bool + Send + 'static,
{
    fn priority(&self) -> Priority {
        self.priority
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>) {
        if (self.f)(this, event, cx) {
            cx.unsubscribe();
        }
    }
}

closure_handler! {
    /// Handles `E` a fixed number of times, then unsubscribes.
    Repeated(F) { remaining: u32 }
}

impl<E, F> Repeated<E, F> {
    /// # Panics
    /// If `times` is zero.
    pub fn new(times: u32, f: F) -> Self {
        assert!(times > 0, "Repeated handler needs to run at least once");
        Self {
            f,
            priority: Priority::NORMAL,
            remaining: times,
            _event: PhantomData,
        }
    }
}

impl<T, E, F> EventHandler<T, E> for Repeated<E, F>
where
    T: 'static,
    E: Event,
    F: FnMut(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
{
    fn priority(&self) -> Priority {
        self.priority
    }

    fn handle(&mut self, this: &mut T, event: &mut E, cx: &mut Ctx<'_, T>) {
        if self.remaining == 0 {
            cx.unsubscribe();
            return;
        }
        (self.f)(this, event, cx);
        self.remaining -= 1;
        if self.remaining == 0 {
            cx.unsubscribe();
        }
    }
}
