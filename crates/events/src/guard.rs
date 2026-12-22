//! RAII access to a registered listener.

use std::fmt;
use std::ops::{Deref, DerefMut};

use parking_lot::{MappedMutexGuard, MutexGuard};

use crate::reentry::Entered;

/// Exclusive access to a registered listener (or a part of it), from
/// [`Registration::lock`](crate::Registration::lock). Its handlers are skipped while the
/// guard lives on this thread, as if one of them were running; deferred work runs when
/// it is dropped.
#[must_use = "the listener is unlocked when the guard is dropped"]
pub struct ListenerGuard<'a, T: ?Sized> {
    // Declared first: dropped before `entered`, whose drop runs deferred work that may
    // lock the listener again.
    guard: MappedMutexGuard<'a, T>,
    entered: Entered,
}

impl<'a, T: ?Sized> ListenerGuard<'a, T> {
    pub(crate) fn new(guard: MutexGuard<'a, T>, entered: Entered) -> Self
    where
        T: Sized,
    {
        Self {
            guard: MutexGuard::map(guard, |t| t),
            entered,
        }
    }

    /// Narrows the guard to a part of the listener, e.g. `dyn Group` for a GUI.
    pub fn map<U: ?Sized>(this: Self, f: impl FnOnce(&mut T) -> &mut U) -> ListenerGuard<'a, U> {
        ListenerGuard {
            guard: MappedMutexGuard::map(this.guard, f),
            entered: this.entered,
        }
    }
}

impl<T: ?Sized> Deref for ListenerGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> DerefMut for ListenerGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for ListenerGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}
