use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock, Weak};

use parking_lot::{Mutex, RwLock};

use crate::access::{Access, ChildAccess, Reach};
use crate::bus::{Flow, HookFn};
use crate::guard::{Exclusive, ReadGuard, WriteGuard};
use crate::handler::TraitHandler;
use crate::{
    Event, EventBus, EventHandler, EventListener, FnHandler, Handler, HookId, ListenerId, Once,
    Priority, Repeated, ScopeId, Until, reentry,
};

/// What hooks know about the root listener they belong to.
pub(crate) struct Owner {
    pub(crate) id: ListenerId,
    data: OnceLock<Weak<dyn Any + Send + Sync>>,
}

impl Owner {
    pub(crate) fn new(id: ListenerId) -> Self {
        Self {
            id,
            data: OnceLock::new(),
        }
    }
}

fn add_hook<T, E, H>(
    bus: &EventBus,
    owner: &Arc<Owner>,
    access: &Arc<dyn Access<T>>,
    transient: bool,
    scope: Option<ScopeId>,
    handler: H,
) -> HookId
where
    T: 'static,
    E: Event,
    H: EventHandler<T, E>,
{
    let priority = handler.priority();
    let owner = owner.clone();
    let access = access.clone();
    let handler = Mutex::new(handler);
    bus.insert::<E>(
        owner.id,
        priority,
        transient,
        scope,
        move |hook_id| -> HookFn<E> {
            Box::new(move |event: &mut E, bus: &EventBus| {
                let mut remove = false;
                let reach = access.with(bus, &mut |this: &mut T, scope| {
                    let mut cx = Ctx {
                        bus,
                        owner: &owner,
                        access: &access,
                        current: Some(hook_id),
                        remove_current: false,
                        transient: true,
                        scope,
                    };
                    handler.lock().handle(this, event, &mut cx);
                    remove = cx.remove_current;
                });
                if remove || reach == Reach::Dead {
                    Flow::Remove
                } else {
                    Flow::Continue
                }
            })
        },
    )
}

/// Closure sugar shared by [`Subscriber`] and [`Ctx`].
macro_rules! hook_sugar {
    () => {
        /// Subscribes a closure handler with [`Priority::NORMAL`].
        pub fn on<E: Event>(
            &self,
            f: impl FnMut(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            self.hook::<E, _>(FnHandler::new(f))
        }

        /// Subscribes a closure handler with the given priority.
        pub fn on_priority<E: Event>(
            &self,
            priority: Priority,
            f: impl FnMut(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            self.hook::<E, _>(FnHandler::new(f).with_priority(priority))
        }

        /// Handles the next `E` only. See [`Once`].
        pub fn once<E: Event>(
            &self,
            f: impl FnOnce(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            self.hook::<E, _>(Once::new(f))
        }

        /// Handles `E` until the closure returns `true`. See [`Until`].
        pub fn until<E: Event>(
            &self,
            f: impl FnMut(&mut T, &mut E, &mut Ctx<'_, T>) -> bool + Send + 'static,
        ) -> HookId {
            self.hook::<E, _>(Until::new(f))
        }

        /// Handles `E` `times` times. See [`Repeated`].
        ///
        /// # Panics
        /// If `times` is zero.
        pub fn repeated<E: Event>(
            &self,
            times: u32,
            f: impl FnMut(&mut T, &mut E, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            self.hook::<E, _>(Repeated::new(times, f))
        }

        /// Runs `f` once, on the `events`-th `E` from now (on the next one for `0`);
        /// LiquidBounce's `after(ticks)` with any event as the clock.
        pub fn after<E: Event>(
            &self,
            events: u32,
            f: impl FnOnce(&mut T, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            let mut left = events.max(1);
            let mut f = Some(f);
            self.until::<E>(move |this, _, cx| {
                left -= 1;
                if left > 0 {
                    return false;
                }
                if let Some(f) = f.take() {
                    f(this, cx);
                }
                true
            })
        }

        /// Runs `f` on every `events`-th `E`; LiquidBounce's `every(ticks)`.
        ///
        /// # Panics
        /// If `events` is zero.
        pub fn every<E: Event>(
            &self,
            events: u32,
            mut f: impl FnMut(&mut T, &mut Ctx<'_, T>) + Send + 'static,
        ) -> HookId {
            assert!(events > 0, "`every` needs a period of at least one event");
            let mut count = 0;
            self.on::<E>(move |this, _, cx| {
                count += 1;
                if count == events {
                    count = 0;
                    f(this, cx);
                }
            })
        }
    };
}

/// Collects the hooks of a listener while it is registered; passed to
/// [`EventListener::subscribe`].
pub struct Subscriber<'a, T> {
    bus: &'a EventBus,
    owner: &'a Arc<Owner>,
    access: Arc<dyn Access<T>>,
    this: &'a mut T,
}

impl<'a, T: Send + 'static> Subscriber<'a, T> {
    pub(crate) fn new(
        bus: &'a EventBus,
        owner: &'a Arc<Owner>,
        access: Arc<dyn Access<T>>,
        this: &'a mut T,
    ) -> Self {
        Self {
            bus,
            owner,
            access,
            this,
        }
    }

    /// The listener being subscribed, e.g. to read settings that decide which hooks to add.
    pub fn this(&self) -> &T {
        self.this
    }

    pub fn bus(&self) -> &EventBus {
        self.bus
    }

    pub fn listener_id(&self) -> ListenerId {
        self.owner.id
    }

    /// Subscribes the listener's own [`Handler<E>`] impl, with its
    /// [`priority`](Handler::priority).
    pub fn handler<E: Event>(&self) -> HookId
    where
        T: Handler<E>,
    {
        let priority = Handler::<E>::priority(&*self.this);
        self.hook::<E, _>(TraitHandler::<E> {
            priority,
            _event: PhantomData,
        })
    }

    /// Subscribes any [`EventHandler`].
    pub fn hook<E: Event, H: EventHandler<T, E>>(&self, handler: H) -> HookId {
        add_hook::<T, E, H>(self.bus, self.owner, &self.access, false, None, handler)
    }

    hook_sugar!();

    /// Subscribes a child listener reached through `project`. Its hooks only run while
    /// `project` returns `Some`, `running` returns `true` for it, and the parent is running.
    pub fn child<C: Send + 'static>(
        &mut self,
        project: fn(&mut T) -> Option<&mut C>,
        running: fn(&C) -> bool,
        subscribe: impl FnOnce(&mut Subscriber<'_, C>),
    ) {
        self.child_in_scope(project, running, |_| None, subscribe);
    }

    /// [`child`](Self::child) that is put in the scope that `scope` returns at the time:
    /// the hooks it adds through its [`Ctx`] can be removed on their own, with
    /// [`EventBus::remove_scope`].
    pub fn child_in_scope<C: Send + 'static>(
        &mut self,
        project: fn(&mut T) -> Option<&mut C>,
        running: fn(&C) -> bool,
        scope: fn(&T) -> Option<ScopeId>,
        subscribe: impl FnOnce(&mut Subscriber<'_, C>),
    ) {
        let access: Arc<dyn Access<C>> = Arc::new(ChildAccess {
            parent: self.access.clone(),
            project,
            running,
            scope,
        });
        if let Some(this) = project(self.this) {
            subscribe(&mut Subscriber {
                bus: self.bus,
                owner: self.owner,
                access,
                this,
            });
        }
    }

    /// [`child`](Self::child) for a child that may not exist right now (an inactive
    /// variant of a mode enum): its hooks are collected from `C::default()` instead.
    pub fn child_or_default<C: Default + Send + 'static>(
        &mut self,
        project: fn(&mut T) -> Option<&mut C>,
        running: fn(&C) -> bool,
        subscribe: impl FnOnce(&mut Subscriber<'_, C>),
    ) {
        let access: Arc<dyn Access<C>> = Arc::new(ChildAccess {
            parent: self.access.clone(),
            project,
            running,
            scope: |_| None,
        });
        let mut placeholder;
        let this = match project(self.this) {
            Some(this) => this,
            None => {
                placeholder = C::default();
                &mut placeholder
            }
        };
        subscribe(&mut Subscriber {
            bus: self.bus,
            owner: self.owner,
            access,
            this,
        });
    }
}

impl<T> fmt::Debug for Subscriber<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subscriber")
            .field("listener", &self.owner.id)
            .field("type", &std::any::type_name::<T>())
            .finish_non_exhaustive()
    }
}

/// Context handed to handlers (and to lifecycle hooks like a module's `on_enabled`).
///
/// Hooks added through a `Ctx` are *transient*: a module drops them when it gets
/// disabled (see [`EventBus::remove_transient`]).
pub struct Ctx<'a, T> {
    pub(crate) bus: &'a EventBus,
    pub(crate) owner: &'a Arc<Owner>,
    pub(crate) access: &'a Arc<dyn Access<T>>,
    pub(crate) current: Option<HookId>,
    pub(crate) remove_current: bool,
    pub(crate) transient: bool,
    /// What the hooks added here belong to, see [`EventBus::remove_scope`].
    pub(crate) scope: Option<ScopeId>,
}

impl<T: 'static> Ctx<'_, T> {
    pub fn bus(&self) -> &EventBus {
        self.bus
    }

    pub fn listener_id(&self) -> ListenerId {
        self.owner.id
    }

    /// The hook currently running, if this context belongs to one.
    pub fn current_hook(&self) -> Option<HookId> {
        self.current
    }

    /// Removes the hook that is currently running (a no-op outside of hooks).
    pub fn unsubscribe(&mut self) {
        self.remove_current = true;
    }

    /// Data attached to the root listener with [`Registration::set_owner_data`]
    /// (a module stores its handle there).
    pub fn owner_data(&self) -> Option<Arc<dyn Any + Send + Sync>> {
        self.owner.data.get()?.upgrade()
    }

    /// Emits an event. Hooks of the listener this context belongs to are skipped, as it
    /// is locked right now.
    pub fn emit<E: Event>(&self, event: &mut E) {
        self.bus.emit(event);
    }

    pub fn post<E: Event>(&self, event: E) -> E {
        self.bus.post(event)
    }

    /// See [`defer`](crate::defer).
    pub fn defer(&self, task: impl FnOnce() + 'static) {
        reentry::defer(task);
    }

    /// Subscribes any [`EventHandler`].
    pub fn hook<E: Event, H: EventHandler<T, E>>(&self, handler: H) -> HookId {
        add_hook::<T, E, H>(
            self.bus,
            self.owner,
            self.access,
            self.transient,
            self.scope,
            handler,
        )
    }

    hook_sugar!();

    /// Starts a [sequence](crate::Seq): an `async` block that can wait for events
    /// between steps, LiquidBounce's `sequenceHandler`. It first runs once no listener
    /// is locked on this thread (right after the current handler), and is dropped with
    /// the other transient hooks when a module is disabled.
    ///
    /// ```
    /// # use events::{Ctx, Event, EventBus, EventListener, Seq};
    /// #[derive(Event)]
    /// struct Tick;
    ///
    /// #[derive(Default)]
    /// struct Jumper { jumps: u32 }
    /// impl EventListener for Jumper {}
    ///
    /// let bus = EventBus::new();
    /// let jumper = bus.register(Jumper::default());
    /// jumper.with(|_, cx| {
    ///     cx.sequence(|seq: Seq<Jumper>| async move {
    ///         seq.wait::<Tick>(2).await;
    ///         seq.with(|this, _| this.jumps += 1);
    ///         seq.until::<Tick>(|this| this.jumps >= 3).await;
    ///     });
    /// });
    /// bus.emit(&mut Tick);
    /// assert_eq!(jumper.with(|j, _| j.jumps), Some(0));
    /// bus.emit(&mut Tick);
    /// assert_eq!(jumper.with(|j, _| j.jumps), Some(1));
    /// ```
    pub fn sequence<F, Fut>(&self, f: F)
    where
        T: Send,
        F: FnOnce(crate::Seq<T>) -> Fut,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        crate::sequence::start(self, f);
    }
}

impl<T> fmt::Debug for Ctx<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ctx")
            .field("listener", &self.owner.id)
            .field("current", &self.current)
            .finish_non_exhaustive()
    }
}

/// A cloneable path to a registered listener (or to a child of one): makes [`Ctx`]s
/// outside of handlers.
pub struct Handle<T> {
    pub(crate) bus: EventBus,
    pub(crate) owner: Arc<Owner>,
    pub(crate) access: Arc<dyn Access<T>>,
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        Self {
            bus: self.bus.clone(),
            owner: self.owner.clone(),
            access: self.access.clone(),
        }
    }
}

impl<T: Send + 'static> Handle<T> {
    pub fn bus(&self) -> &EventBus {
        &self.bus
    }

    pub fn listener_id(&self) -> ListenerId {
        self.owner.id
    }

    /// A context whose hooks are transient. Only use it while you hold `&mut T`
    /// (e.g. inside [`Registration::with`]).
    pub fn ctx(&self) -> Ctx<'_, T> {
        Ctx {
            bus: &self.bus,
            owner: &self.owner,
            access: &self.access,
            current: None,
            remove_current: false,
            transient: true,
            scope: None,
        }
    }

    /// [`ctx`](Self::ctx) whose hooks belong to `scope`, too.
    pub fn ctx_in_scope(&self, scope: ScopeId) -> Ctx<'_, T> {
        Ctx {
            scope: Some(scope),
            ..self.ctx()
        }
    }

    /// A handle to a child, like [`Subscriber::child`].
    pub fn child<C: Send + 'static>(
        &self,
        project: fn(&mut T) -> Option<&mut C>,
        running: fn(&C) -> bool,
    ) -> Handle<C> {
        self.child_in_scope(project, running, |_| None)
    }

    /// A handle to a child, like [`Subscriber::child_in_scope`].
    pub fn child_in_scope<C: Send + 'static>(
        &self,
        project: fn(&mut T) -> Option<&mut C>,
        running: fn(&C) -> bool,
        scope: fn(&T) -> Option<ScopeId>,
    ) -> Handle<C> {
        Handle {
            bus: self.bus.clone(),
            owner: self.owner.clone(),
            access: Arc::new(ChildAccess {
                parent: self.access.clone(),
                project,
                running,
                scope,
            }),
        }
    }
}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Handle")
            .field("listener", &self.owner.id)
            .field("type", &std::any::type_name::<T>())
            .finish()
    }
}

/// A registered listener. Dropping it does not unregister the listener; call
/// [`unregister`](Self::unregister) (hooks of a dropped listener go away on their own
/// once every `Registration` of it is gone).
pub struct Registration<L> {
    handle: Handle<L>,
    cell: Arc<RwLock<L>>,
}

impl<L> Clone for Registration<L> {
    fn clone(&self) -> Self {
        Self {
            handle: self.handle.clone(),
            cell: self.cell.clone(),
        }
    }
}

impl<L: EventListener> Registration<L> {
    pub(crate) fn new(
        bus: EventBus,
        owner: Arc<Owner>,
        access: Arc<dyn Access<L>>,
        cell: Arc<RwLock<L>>,
    ) -> Self {
        Self {
            handle: Handle { bus, owner, access },
            cell,
        }
    }

    pub fn id(&self) -> ListenerId {
        self.handle.owner.id
    }

    pub fn bus(&self) -> &EventBus {
        &self.handle.bus
    }

    pub fn handle(&self) -> &Handle<L> {
        &self.handle
    }

    /// Shared access until the guard is dropped (many readers at once, e.g. a GUI and
    /// an API thread). `None` if this thread holds the listener already (from one of
    /// its own handlers, or another guard); use [`defer`](crate::defer) there.
    pub fn read(&self) -> Option<ReadGuard<'_, L>> {
        let entered = reentry::enter(self.id())?;
        Some(ReadGuard::new(self.cell.read(), entered))
    }

    /// Exclusive access until the guard is dropped. `None` like [`read`](Self::read).
    ///
    /// ```
    /// # use events::{EventBus, EventListener};
    /// #[derive(Default)]
    /// struct Counter { hits: u32 }
    /// impl EventListener for Counter {}
    ///
    /// let counter = EventBus::new().register(Counter::default());
    /// counter.write().unwrap().hits += 1;
    /// assert_eq!(counter.read().unwrap().hits, 1);
    /// ```
    pub fn write(&self) -> Option<WriteGuard<'_, L>> {
        let entered = reentry::enter(self.id())?;
        Some(WriteGuard::new(
            Exclusive::new(&self.cell, &self.handle),
            entered,
        ))
    }

    /// Exclusive access for `f`, with a context for adding (transient) hooks.
    /// `None` like [`read`](Self::read).
    pub fn with<R>(&self, f: impl FnOnce(&mut L, &mut Ctx<'_, L>) -> R) -> Option<R> {
        let _entered = reentry::enter(self.id())?;
        let mut listener = Exclusive::new(&self.cell, &self.handle);
        let mut cx = self.handle.ctx();
        Some(f(&mut listener, &mut cx))
    }

    /// Attaches data that every [`Ctx`] of this listener can reach through
    /// [`Ctx::owner_data`]. Can only be set once; returns whether it was set.
    pub fn set_owner_data(&self, data: Weak<dyn Any + Send + Sync>) -> bool {
        self.handle.owner.data.set(data).is_ok()
    }

    /// Removes every hook of this listener. Final, like LiquidBounce's `unregister`.
    pub fn unregister(&self) {
        self.handle.bus.unsubscribe_listener(self.id());
    }
}

impl<L> fmt::Debug for Registration<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registration")
            .field("handle", &self.handle)
            .finish_non_exhaustive()
    }
}
