//! Type-erased paths from the bus to a (possibly nested) listener.

use std::sync::{Arc, Weak};

use parking_lot::{RwLock, RwLockUpgradableReadGuard};

use crate::context::Owner;
use crate::{EventBus, EventListener, Handle, ScopeId, reentry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The target was running and the callback ran.
    Called,
    /// Something on the path was not running (or was locked by this thread).
    Skipped,
    /// The root listener was dropped; hooks pointing at it can go.
    Dead,
}

pub(crate) type Visit<'a, T> = &'a mut dyn FnMut(&mut T, Option<ScopeId>);

pub(crate) trait Access<T>: Send + Sync + 'static {
    /// `f` also gets the innermost scope on the path, for the hooks it adds.
    fn with(&self, bus: &EventBus, f: Visit<'_, T>) -> Reach;
}

pub(crate) struct RootAccess<L> {
    pub(crate) cell: Weak<RwLock<L>>,
    pub(crate) owner: Arc<Owner>,
}

impl<L: EventListener> Access<L> for RootAccess<L> {
    fn with(&self, bus: &EventBus, f: Visit<'_, L>) -> Reach {
        let Some(cell) = self.cell.upgrade() else {
            return Reach::Dead;
        };
        let Some(_entered) = reentry::enter(self.owner.id) else {
            return Reach::Skipped;
        };
        // Checking `running` only needs shared access, so readers are not blocked by
        // events for listeners that are off (most modules are disabled).
        let listener = cell.upgradable_read();
        if !listener.running() {
            return Reach::Skipped;
        }
        let mut listener = RwLockUpgradableReadGuard::upgrade(listener);
        f(&mut listener, None);
        listener.update_state(true, &|| Handle {
            bus: bus.clone(),
            owner: self.owner.clone(),
            access: Arc::new(Self {
                cell: self.cell.clone(),
                owner: self.owner.clone(),
            }),
        });
        Reach::Called
    }
}

pub(crate) type Project<P, C> = fn(&mut P) -> Option<&mut C>;

pub(crate) struct ChildAccess<P, C> {
    pub(crate) parent: Arc<dyn Access<P>>,
    pub(crate) project: Project<P, C>,
    pub(crate) running: fn(&C) -> bool,
    /// The scope the parent puts the child in, if any.
    pub(crate) scope: fn(&P) -> Option<ScopeId>,
}

impl<P: 'static, C: 'static> Access<C> for ChildAccess<P, C> {
    fn with(&self, bus: &EventBus, f: Visit<'_, C>) -> Reach {
        let mut called = false;
        let reach = self.parent.with(bus, &mut |parent, scope| {
            let scope = (self.scope)(parent).or(scope);
            if let Some(child) = (self.project)(parent)
                && (self.running)(child)
            {
                f(child, scope);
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
