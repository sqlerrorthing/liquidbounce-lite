//! RAII access to a registered listener.

use std::fmt;
use std::ops::{Deref, DerefMut};

use parking_lot::{MappedRwLockReadGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::reentry::Entered;
use crate::{EventListener, Handle};

/// Shared access to a registered listener (or a part of it), from
/// [`Registration::read`](crate::Registration::read). Other threads may read at the
/// same time; handlers of the listener wait until it is dropped (on this thread they are
/// skipped, as if one of them were running).
#[must_use = "the listener is unlocked when the guard is dropped"]
pub struct ReadGuard<'a, T: ?Sized> {
    // Declared first: dropped before `entered`, whose drop runs deferred work that may
    // lock the listener again.
    guard: MappedRwLockReadGuard<'a, T>,
    entered: Entered,
}

/// The locked listener. It [updates its state](EventListener::update_state) before it
/// unlocks it, so no handler sees a change of which a group was not told yet.
pub(crate) struct Exclusive<'a, L: EventListener> {
    listener: RwLockWriteGuard<'a, L>,
    handle: &'a Handle<L>,
}

impl<'a, L: EventListener> Exclusive<'a, L> {
    pub(crate) fn new(cell: &'a RwLock<L>, handle: &'a Handle<L>) -> Self {
        Self {
            listener: cell.write(),
            handle,
        }
    }
}

impl<L: EventListener> Deref for Exclusive<'_, L> {
    type Target = L;

    fn deref(&self) -> &L {
        &self.listener
    }
}

impl<L: EventListener> DerefMut for Exclusive<'_, L> {
    fn deref_mut(&mut self) -> &mut L {
        &mut self.listener
    }
}

impl<L: EventListener> Drop for Exclusive<'_, L> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.listener.update_state(true, &|| self.handle.clone());
        }
    }
}

/// A part of what `whole` locks. A mapped guard of `parking_lot` would lose the way back to
/// the whole listener, which has to be told when it is unlocked.
struct Part<'a, T: ?Sized, G, M> {
    whole: Box<dyn DerefMut<Target = T> + 'a>,
    get: G,
    get_mut: M,
}

impl<T: ?Sized, U: ?Sized, G, M> Deref for Part<'_, T, G, M>
where
    G: Fn(&T) -> &U,
    M: Fn(&mut T) -> &mut U,
{
    type Target = U;

    fn deref(&self) -> &U {
        (self.get)(&self.whole)
    }
}

impl<T: ?Sized, U: ?Sized, G, M> DerefMut for Part<'_, T, G, M>
where
    G: Fn(&T) -> &U,
    M: Fn(&mut T) -> &mut U,
{
    fn deref_mut(&mut self) -> &mut U {
        (self.get_mut)(&mut self.whole)
    }
}

/// Exclusive access to a registered listener (or a part of it), from
/// [`Registration::write`](crate::Registration::write). Handlers of the listener are
/// skipped on this thread while it lives, as if one of them were running; deferred work
/// runs when it is dropped.
#[must_use = "the listener is unlocked when the guard is dropped"]
pub struct WriteGuard<'a, T: ?Sized> {
    // Declared first, like in `ReadGuard`.
    guard: Box<dyn DerefMut<Target = T> + 'a>,
    entered: Entered,
}

impl<'a, T> ReadGuard<'a, T> {
    pub(crate) fn new(guard: RwLockReadGuard<'a, T>, entered: Entered) -> Self {
        Self {
            guard: RwLockReadGuard::map(guard, |t| t),
            entered,
        }
    }
}

impl<'a, T: ?Sized> ReadGuard<'a, T> {
    /// Narrows the guard to a part of the listener, e.g. `dyn Group` for a GUI.
    pub fn map<U: ?Sized>(this: Self, f: impl FnOnce(&T) -> &U) -> ReadGuard<'a, U> {
        ReadGuard {
            guard: MappedRwLockReadGuard::map(this.guard, f),
            entered: this.entered,
        }
    }
}

impl<'a, T: EventListener> WriteGuard<'a, T> {
    pub(crate) fn new(listener: Exclusive<'a, T>, entered: Entered) -> Self {
        Self {
            guard: Box::new(listener),
            entered,
        }
    }
}

impl<'a, T: ?Sized + 'a> WriteGuard<'a, T> {
    /// Narrows the guard to a part of the listener, e.g. `dyn Group` for a GUI. Both
    /// functions return the same part.
    pub fn map<U: ?Sized + 'a>(
        this: Self,
        get: impl Fn(&T) -> &U + 'a,
        get_mut: impl Fn(&mut T) -> &mut U + 'a,
    ) -> WriteGuard<'a, U> {
        WriteGuard {
            guard: Box::new(Part {
                whole: this.guard,
                get,
                get_mut,
            }),
            entered: this.entered,
        }
    }
}

impl<T: ?Sized> Deref for ReadGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> Deref for WriteGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> DerefMut for WriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for ReadGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for WriteGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}
