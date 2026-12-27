use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;

use crate::{Event, EventListener, Priority, Subscriber};

/// A value recomputed from every `E` while its owner is running; LiquidBounce's
/// `computedOn`.
///
/// Put it in a listener as a child (in a config struct: `#[config(listener)]`).
///
/// ```
/// # use events::{ComputedOn, Event, EventBus, EventListener, Subscriber};
/// # #[derive(Event)] struct Tick;
/// struct Timer { ticks: ComputedOn<Tick, u32> }
///
/// impl EventListener for Timer {
///     fn subscribe(sub: &mut Subscriber<'_, Self>) {
///         sub.child(|t| Some(&mut t.ticks), |_, _| true, ComputedOn::subscribe);
///     }
/// }
///
/// let bus = EventBus::new();
/// let timer = bus.register(Timer { ticks: ComputedOn::new(0, |_, ticks| *ticks += 1) });
/// bus.emit(&mut Tick);
/// assert_eq!(timer.with(|t, _| *t.ticks), Some(1));
/// ```
pub struct ComputedOn<E, V> {
    value: V,
    compute: fn(&E, &mut V),
    priority: Priority,
    _event: PhantomData<fn(&E)>,
}

impl<E, V> ComputedOn<E, V> {
    pub fn new(initial: V, compute: fn(&E, &mut V)) -> Self {
        Self {
            value: initial,
            compute,
            priority: Priority::NORMAL,
            _event: PhantomData,
        }
    }

    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }

    pub fn get(&self) -> &V {
        &self.value
    }

    pub fn set(&mut self, value: V) {
        self.value = value;
    }
}

impl<E, V> Deref for ComputedOn<E, V> {
    type Target = V;

    fn deref(&self) -> &V {
        &self.value
    }
}

impl<E: Event, V: Send + Sync + 'static> EventListener for ComputedOn<E, V> {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        let priority = sub.this().priority;
        sub.on_priority::<E>(priority, |this, event, _| {
            (this.compute)(event, &mut this.value)
        });
    }
}

impl<E, V: fmt::Debug> fmt::Debug for ComputedOn<E, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ComputedOn<{}>({:?})",
            std::any::type_name::<E>(),
            self.value
        )
    }
}
