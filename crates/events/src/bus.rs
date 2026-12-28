use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::fmt;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use parking_lot::RwLock;

use crate::access::{Access, RootAccess};
use crate::context::{Owner, Registration, Subscriber};
use crate::guard::Exclusive;
use crate::{Event, EventListener, Priority, reentry};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// Identifies one registered listener (and everything nested in it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ListenerId(u64);

impl ListenerId {
    pub(crate) fn next() -> Self {
        Self(next_id())
    }
}

/// Identifies one hook; pass it to [`EventBus::unsubscribe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HookId {
    event: TypeId,
    id: u64,
}

/// Groups the hooks that part of a listener adds at runtime, so that
/// [`EventBus::remove_scope`] can remove just those. A switched group has one for each time
/// it is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(u64);

impl ScopeId {
    /// A scope unlike any other.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(next_id())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Remove,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct HookMeta {
    pub(crate) id: u64,
    pub(crate) owner: ListenerId,
    pub(crate) priority: Priority,
    /// Registered at runtime (through a [`Ctx`](crate::Ctx)) rather than while
    /// subscribing; see [`EventBus::remove_transient`].
    pub(crate) transient: bool,
    pub(crate) scope: Option<ScopeId>,
}

pub(crate) type HookFn<E> = Box<dyn Fn(&mut E, &EventBus) -> Flow + Send + Sync>;

struct Hook<E> {
    meta: HookMeta,
    removed: AtomicBool,
    call: HookFn<E>,
}

/// Handlers of one event type, sorted by priority. Dispatch iterates over a snapshot,
/// so handlers may (un)subscribe while an event is being dispatched.
struct HookList<E> {
    hooks: RwLock<Arc<[Arc<Hook<E>>]>>,
}

trait ErasedList: Any + Send + Sync {
    fn retain(&self, keep: &mut dyn FnMut(&HookMeta) -> bool);
    fn len(&self) -> usize;
}

impl<E: 'static> ErasedList for HookList<E> {
    fn retain(&self, keep: &mut dyn FnMut(&HookMeta) -> bool) {
        let mut hooks = self.hooks.write();
        if hooks.iter().all(|hook| keep(&hook.meta)) {
            return;
        }
        let kept: Vec<_> = hooks
            .iter()
            .filter(|hook| {
                let keep = keep(&hook.meta);
                if !keep {
                    hook.removed.store(true, Ordering::Release);
                }
                keep
            })
            .cloned()
            .collect();
        *hooks = kept.into();
    }

    fn len(&self) -> usize {
        self.hooks.read().len()
    }
}

#[derive(Default)]
struct Inner {
    lists: RwLock<HashMap<TypeId, Arc<dyn ErasedList>>>,
    shared: RwLock<HashMap<TypeId, Box<dyn Any + Send + Sync>>>,
}

/// Dispatches events to the hooks of registered listeners.
///
/// Cheap to clone: clones share the same hooks.
#[derive(Clone, Default)]
pub struct EventBus {
    inner: Arc<Inner>,
}

impl fmt::Debug for EventBus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lists = self.inner.lists.read();
        let hooks: usize = lists.values().map(|list| list.len()).sum();
        f.debug_struct("EventBus")
            .field("event_types", &lists.len())
            .field("hooks", &hooks)
            .finish()
    }
}

impl EventBus {
    pub fn new() -> Self {
        Self::default()
    }

    /// The bus's own `T`, created with its default on first use; what an `object` is in
    /// LiquidBounce, but one per bus instead of one per process. Handlers get to it
    /// through [`Ctx::bus`](crate::Ctx::bus).
    ///
    /// `T` is a handle: every call returns a clone, so clones must share their state (an
    /// `Arc` inside). It must not hold the bus, or neither is ever dropped.
    pub fn shared<T: Clone + Default + Send + Sync + 'static>(&self) -> T {
        let id = TypeId::of::<T>();
        if let Some(shared) = self.inner.shared.read().get(&id) {
            return shared.downcast_ref::<T>().expect("keyed by type").clone();
        }
        // Outside of the lock, in case `T` needs another shared value.
        let new = T::default();
        let mut shared = self.inner.shared.write();
        let shared = shared.entry(id).or_insert_with(|| Box::new(new));
        shared.downcast_ref::<T>().expect("keyed by type").clone()
    }

    fn list<E: Event>(&self) -> Option<Arc<HookList<E>>> {
        let list = self.inner.lists.read().get(&TypeId::of::<E>())?.clone();
        let list: Arc<dyn Any + Send + Sync> = list;
        list.downcast().ok()
    }

    fn list_or_insert<E: Event>(&self) -> Arc<HookList<E>> {
        if let Some(list) = self.list::<E>() {
            return list;
        }
        let list = self
            .inner
            .lists
            .write()
            .entry(TypeId::of::<E>())
            .or_insert_with(|| {
                Arc::new(HookList::<E> {
                    hooks: RwLock::new(Arc::from([])),
                })
            })
            .clone();
        let list: Arc<dyn Any + Send + Sync> = list;
        match list.downcast() {
            Ok(list) => list,
            Err(_) => unreachable!("hook list registered under the wrong TypeId"),
        }
    }

    pub(crate) fn insert<E: Event>(
        &self,
        owner: ListenerId,
        priority: Priority,
        transient: bool,
        scope: Option<ScopeId>,
        make: impl FnOnce(HookId) -> HookFn<E>,
    ) -> HookId {
        let meta = HookMeta {
            id: next_id(),
            owner,
            priority,
            transient,
            scope,
        };
        let hook_id = HookId {
            event: TypeId::of::<E>(),
            id: meta.id,
        };
        let hook = Arc::new(Hook {
            meta,
            removed: AtomicBool::new(false),
            call: make(hook_id),
        });
        let list = self.list_or_insert::<E>();
        let mut hooks = list.hooks.write();
        // Higher priority first; equal priorities keep registration order.
        let at = hooks.partition_point(|other| other.meta.priority >= priority);
        let mut new = Vec::with_capacity(hooks.len() + 1);
        new.extend_from_slice(&hooks[..at]);
        new.push(hook);
        new.extend_from_slice(&hooks[at..]);
        *hooks = new.into();
        hook_id
    }

    /// Calls every running hook of `E`, highest priority first.
    ///
    /// A panicking handler is logged and skipped; the others still run.
    pub fn emit<E: Event>(&self, event: &mut E) {
        let Some(list) = self.list::<E>() else {
            return;
        };
        let snapshot = list.hooks.read().clone();
        let mut finished = Vec::new();
        for hook in snapshot.iter() {
            if hook.removed.load(Ordering::Acquire) {
                continue;
            }
            match panic::catch_unwind(AssertUnwindSafe(|| (hook.call)(event, self))) {
                Ok(Flow::Continue) => {}
                Ok(Flow::Remove) => {
                    hook.removed.store(true, Ordering::Release);
                    finished.push(hook.meta.id);
                }
                Err(payload) => {
                    let message = payload
                        .downcast_ref::<&str>()
                        .copied()
                        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                        .unwrap_or("<non-string panic>");
                    log::error!("handler of {} panicked: {message}", type_name::<E>());
                }
            }
        }
        if !finished.is_empty() {
            list.retain(&mut |meta| !finished.contains(&meta.id));
        }
    }

    /// [`emit`](Self::emit) for an owned event; returns it so the caller can inspect
    /// what handlers changed (e.g. whether it was cancelled).
    pub fn post<E: Event>(&self, mut event: E) -> E {
        self.emit(&mut event);
        event
    }

    /// Whether anything listens to `E`; use it to skip building expensive events.
    pub fn has_hooks<E: Event>(&self) -> bool {
        self.list::<E>().is_some_and(|list| list.len() > 0)
    }

    /// Removes one hook. Returns whether it was still registered.
    pub fn unsubscribe(&self, hook: HookId) -> bool {
        let Some(list) = self.inner.lists.read().get(&hook.event).cloned() else {
            return false;
        };
        let mut found = false;
        list.retain(&mut |meta| {
            let matches = meta.id == hook.id;
            found |= matches;
            !matches
        });
        found
    }

    fn retain_all(&self, mut keep: impl FnMut(&HookMeta) -> bool) {
        let lists: Vec<_> = self.inner.lists.read().values().cloned().collect();
        for list in lists {
            list.retain(&mut keep);
        }
    }

    /// Removes every hook of a listener, including those of its children.
    pub fn unsubscribe_listener(&self, listener: ListenerId) {
        self.retain_all(|meta| meta.owner != listener);
    }

    /// Removes the hooks a listener registered at runtime through a [`Ctx`](crate::Ctx)
    /// (`once`, `until`, ...), keeping the ones from [`EventListener::subscribe`].
    ///
    /// Modules call this when they get disabled, like LiquidBounce cancels a module's
    /// sequences.
    pub fn remove_transient(&self, listener: ListenerId) {
        self.retain_all(|meta| !(meta.owner == listener && meta.transient));
    }

    /// Removes the hooks that were added at runtime in a scope, see
    /// [`Subscriber::child_in_scope`].
    pub fn remove_scope(&self, scope: ScopeId) {
        self.retain_all(|meta| meta.scope != Some(scope));
    }

    /// Registers a listener and collects its hooks.
    pub fn register<L: EventListener>(&self, listener: L) -> Registration<L> {
        self.register_shared(Arc::new(RwLock::new(listener)))
    }

    /// [`register`](Self::register) for a listener that is already shared.
    pub fn register_shared<L: EventListener>(&self, cell: Arc<RwLock<L>>) -> Registration<L> {
        let id = ListenerId::next();
        let owner = Arc::new(Owner::new(id));
        let access: Arc<dyn Access<L>> = Arc::new(RootAccess {
            cell: Arc::downgrade(&cell),
            owner: owner.clone(),
        });
        let registration =
            Registration::new(self.clone(), owner.clone(), access.clone(), cell.clone());
        {
            let _entered = reentry::enter(id);
            let mut listener = Exclusive::new(&cell, registration.handle());
            let mut sub = Subscriber::new(self, &owner, access.clone(), &mut listener);
            L::subscribe(&mut sub);
        }
        registration
    }
}
