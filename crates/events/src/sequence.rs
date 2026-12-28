//! Sequences: `async` handlers that wait for events between steps, a Rust take on
//! LiquidBounce's `sequenceHandler` / `waitTicks` / `tickUntil`.
//!
//! There is no runtime: a sequence is polled when an event it waits for arrives, from
//! that event's dispatch, after the listener was found running. The listener is *not*
//! locked while the sequence runs; [`Seq::with`] locks it for one step at a time.

use std::fmt;
use std::future::{Future, poll_fn};
use std::panic::{self, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, Waker};

use parking_lot::Mutex;

use crate::access::{Access, Reach};
use crate::bus::Flow;
use crate::context::Owner;
use crate::{Ctx, Event, EventBus, HookId, Priority, ScopeId, reentry};

type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A running sequence. Owned by the hook it currently waits on, so removing that hook
/// (e.g. when a module is disabled) drops the sequence.
struct Task {
    future: Mutex<Option<BoxFuture>>,
    /// Set when the task was woken while it was being polled.
    repoll: AtomicBool,
}

impl Task {
    fn poll(&self) {
        loop {
            let Some(mut slot) = self.future.try_lock() else {
                self.repoll.store(true, Ordering::Release);
                return;
            };
            if let Some(future) = slot.as_mut() {
                let mut cx = Context::from_waker(Waker::noop());
                match panic::catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(&mut cx))) {
                    Ok(Poll::Pending) => {}
                    Ok(Poll::Ready(())) => *slot = None,
                    Err(_) => {
                        log::error!("a sequence panicked and was stopped");
                        *slot = None;
                    }
                }
            }
            drop(slot);
            if !self.repoll.swap(false, Ordering::AcqRel) {
                return;
            }
        }
    }
}

pub(crate) fn start<T, F, Fut>(cx: &Ctx<'_, T>, f: F)
where
    T: Send + 'static,
    F: FnOnce(Seq<T>) -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    let task = Arc::new_cyclic(|task: &Weak<Task>| {
        let seq = Seq {
            bus: cx.bus.clone(),
            owner: cx.owner.clone(),
            access: cx.access.clone(),
            transient: cx.transient,
            scope: cx.scope,
            task: task.clone(),
        };
        Task {
            future: Mutex::new(Some(Box::pin(f(seq)))),
            repoll: AtomicBool::new(false),
        }
    });
    reentry::defer(move || task.poll());
}

/// The handle a sequence gets; see [`Ctx::sequence`].
///
/// Only await the futures it returns inside a sequence: they are what resumes it.
pub struct Seq<T> {
    bus: EventBus,
    owner: Arc<Owner>,
    access: Arc<dyn Access<T>>,
    transient: bool,
    scope: Option<ScopeId>,
    task: Weak<Task>,
}

impl<T: Send + 'static> Seq<T> {
    pub fn bus(&self) -> &EventBus {
        &self.bus
    }

    /// Runs one step with the listener locked. `None` if it is not running right now
    /// (disabled, or an inactive mode) or was dropped.
    pub fn with<R>(&self, f: impl FnOnce(&mut T, &mut Ctx<'_, T>) -> R) -> Option<R> {
        let mut f = Some(f);
        let mut out = None;
        self.access.with(&self.bus, &mut |this, _| {
            if let Some(f) = f.take() {
                let mut cx = Ctx {
                    bus: &self.bus,
                    owner: &self.owner,
                    access: &self.access,
                    current: None,
                    remove_current: false,
                    transient: self.transient,
                    scope: self.scope,
                };
                out = Some(f(this, &mut cx));
            }
        });
        out
    }

    /// Waits for the first `E` (handled while the listener runs) for which `f` returns
    /// `Some`, and yields that value; the way to read data out of an event.
    pub async fn event<E: Event, R: Send + 'static>(
        &self,
        f: impl FnMut(&mut E) -> Option<R> + Send + 'static,
    ) -> R {
        let slot = Arc::new(Mutex::new(None));
        self.wake_on::<E, R>(slot.clone(), f);
        poll_fn(|_| match slot.lock().take() {
            Some(value) => Poll::Ready(value),
            None => Poll::Pending,
        })
        .await
    }

    /// Waits for the next `E`.
    pub async fn next<E: Event>(&self) {
        self.event::<E, ()>(|_| Some(())).await;
    }

    /// Waits for `count` `E`s; LiquidBounce's `waitTicks` with any event as the clock.
    pub async fn wait<E: Event>(&self, count: u32) {
        for _ in 0..count {
            self.next::<E>().await;
        }
    }

    /// Checks `condition` now and then on every `E` until it holds; LiquidBounce's
    /// `tickUntil`.
    pub async fn until<E: Event>(&self, mut condition: impl FnMut(&mut T) -> bool) {
        while self.with(|this, _| condition(this)) != Some(true) {
            self.next::<E>().await;
        }
    }

    fn wake_on<E: Event, R: Send + 'static>(
        &self,
        slot: Arc<Mutex<Option<R>>>,
        f: impl FnMut(&mut E) -> Option<R> + Send + 'static,
    ) -> Option<HookId> {
        let task = self.task.upgrade()?;
        let access = self.access.clone();
        let f = Mutex::new(f);
        Some(self.bus.insert::<E>(
            self.owner.id,
            Priority::NORMAL,
            self.transient,
            self.scope,
            move |_| {
                Box::new(move |event: &mut E, bus: &EventBus| {
                    match access.with(bus, &mut |_, _| {}) {
                        Reach::Dead => return Flow::Remove,
                        Reach::Skipped => return Flow::Continue,
                        Reach::Called => {}
                    }
                    let Some(value) = (f.lock())(event) else {
                        return Flow::Continue;
                    };
                    *slot.lock() = Some(value);
                    task.poll();
                    Flow::Remove
                })
            },
        ))
    }
}

impl<T> fmt::Debug for Seq<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Seq")
            .field("listener", &self.owner.id)
            .field("type", &std::any::type_name::<T>())
            .finish_non_exhaustive()
    }
}
