//! RAII access to a registered listener.

use std::fmt;
use std::ops::{Deref, DerefMut};

use parking_lot::{
    MappedRwLockReadGuard, MappedRwLockWriteGuard, RwLockReadGuard, RwLockWriteGuard,
};

use crate::reentry::Entered;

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

/// Exclusive access to a registered listener (or a part of it), from
/// [`Registration::write`](crate::Registration::write). Handlers of the listener are
/// skipped on this thread while it lives, as if one of them were running; deferred work
/// runs when it is dropped.
#[must_use = "the listener is unlocked when the guard is dropped"]
pub struct WriteGuard<'a, T: ?Sized> {
    guard: MappedRwLockWriteGuard<'a, T>,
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

impl<'a, T> WriteGuard<'a, T> {
    pub(crate) fn new(guard: RwLockWriteGuard<'a, T>, entered: Entered) -> Self {
        Self {
            guard: RwLockWriteGuard::map(guard, |t| t),
            entered,
        }
    }
}

impl<'a, T: ?Sized> WriteGuard<'a, T> {
    /// Narrows the guard to a part of the listener, e.g. `dyn Group` for a GUI.
    pub fn map<U: ?Sized>(this: Self, f: impl FnOnce(&mut T) -> &mut U) -> WriteGuard<'a, U> {
        WriteGuard {
            guard: MappedRwLockWriteGuard::map(this.guard, f),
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
