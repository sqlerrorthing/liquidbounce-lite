//! Type-erased paths from the bus to a (possibly nested) listener.

use std::sync::{Arc, Weak};

use parking_lot::{RwLock, RwLockUpgradableReadGuard};

use crate::{EventBus, EventListener, ListenerId, reentry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The target was running and the callback ran.
    Called,
    /// Something on the path was not running (or was locked by this thread).
    Skipped,
    /// The root listener was dropped; hooks pointing at it can go.
    Dead,
}

pub(crate) trait Access<T>: Send + Sync + 'static {
    fn with(&self, bus: &EventBus, f: &mut dyn FnMut(&mut T)) -> Reach;
}

pub(crate) struct RootAccess<L> {
    pub(crate) cell: Weak<RwLock<L>>,
    pub(crate) id: ListenerId,
}

impl<L: EventListener> Access<L> for RootAccess<L> {
    fn with(&self, bus: &EventBus, f: &mut dyn FnMut(&mut L)) -> Reach {
        let Some(cell) = self.cell.upgrade() else {
            return Reach::Dead;
        };
        let Some(_entered) = reentry::enter(self.id) else {
            return Reach::Skipped;
        };
        // Checking `running` only needs shared access, so readers are not blocked by
        // events for listeners that are off (most modules are disabled).
        let listener = cell.upgradable_read();
        if !listener.running(bus) {
            return Reach::Skipped;
        }
        let mut listener = RwLockUpgradableReadGuard::upgrade(listener);
        f(&mut listener);
        Reach::Called
    }
}

pub(crate) type Project<P, C> = fn(&mut P) -> Option<&mut C>;

pub(crate) struct ChildAccess<P, C> {
    pub(crate) parent: Arc<dyn Access<P>>,
    pub(crate) project: Project<P, C>,
    pub(crate) running: fn(&C, &EventBus) -> bool,
}

impl<P: 'static, C: 'static> Access<C> for ChildAccess<P, C> {
    fn with(&self, bus: &EventBus, f: &mut dyn FnMut(&mut C)) -> Reach {
        let mut called = false;
        let reach = self.parent.with(bus, &mut |parent| {
            if let Some(child) = (self.project)(parent)
                && (self.running)(child, bus)
            {
                f(child);
                called = true;
            }
        });
        match reach {
            Reach::Dead => Reach::Dead,
            _ if called => Reach::Called,
            _ => Reach::Skipped,
        }
    }
}
