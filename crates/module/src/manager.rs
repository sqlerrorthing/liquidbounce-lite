use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use configuration::{
    Error, Field, Group, Identifier, InPlace, Node, NodeValue, Value, binary, group,
};
use events::{
    EventBus, EventListener, Handle, ListenerId, ReadGuard, Registration, Subscriber, WriteGuard,
};
use parking_lot::{Mutex, RwLock};
use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, Visitor};
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserializer, Serialize, Serializer};

use crate::{
    Bind, BindAction, Category, DynModule, Input, InputAction, InputDevice, Module, ModuleInfo,
    ModuleToggled,
};

/// What the bus owns: the module plus the state its handlers depend on.
struct ModuleCell<M> {
    enabled: bool,
    module: M,
}

impl<M: Module> EventListener for ModuleCell<M> {
    fn running(&self) -> bool {
        (self.enabled || M::INFO.not_activatable) && self.module.should_run()
    }

    /// The module is the only child; its own `running` (and its fields') gate the rest.
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child(|cell| Some(&mut cell.module), M::running, M::subscribe);
    }

    /// A module that is not activatable always counts as enabled, as its handlers run.
    fn update_state(&mut self, parent_enabled: bool, path: &dyn Fn() -> Handle<Self>) {
        let enabled = parent_enabled && (self.enabled || M::INFO.not_activatable);
        self.module.update_state(enabled, &|| {
            path().child(|cell| Some(&mut cell.module), M::running)
        });
    }
}

struct State {
    bind: Bind,
    hidden: bool,
}

/// Lets a [`Ctx`](events::Ctx) find its module (and manager) without knowing the
/// module type.
pub(crate) struct ModuleRef {
    module: Weak<dyn DynModule>,
    manager: Weak<Shared>,
}

impl ModuleRef {
    pub(crate) fn get(&self) -> Option<Arc<dyn DynModule>> {
        self.module.upgrade()
    }

    pub(crate) fn manager(&self) -> Option<ModuleManager> {
        self.manager.upgrade().map(ModuleManager)
    }
}

struct ModuleInner<M> {
    reg: Registration<ModuleCell<M>>,
    module: Handle<M>,
    /// Mirror of `ModuleCell::enabled` that can be read without locking the module.
    enabled: AtomicBool,
    state: Mutex<State>,
    this: Weak<ModuleInner<M>>,
    module_ref: Arc<ModuleRef>,
}

static BIND: Field = Field::new("bind", "bind", &());
static HIDDEN: Field = Field::new("hidden", "hidden", &());

/// The serialized form of a module.
#[derive(Serialize)]
struct ModuleData<'a> {
    enabled: bool,
    bind: Bind,
    hidden: bool,
    settings: &'a dyn erased_serde::Serialize,
}

impl<M: Module> ModuleInner<M> {
    /// Flips the state and runs the hook. Returns whether anything changed.
    fn apply_enabled(&self, cell: &mut ModuleCell<M>, enabled: bool) -> bool {
        if cell.enabled == enabled || (enabled && M::INFO.not_activatable) {
            return false;
        }
        let mut cx = self.module.ctx();
        if enabled {
            cell.enabled = true;
            self.enabled.store(true, Ordering::Release);
            cell.module.on_enabled(&mut cx);
        } else {
            cell.module.on_disabled(&mut cx);
            cell.enabled = false;
            self.enabled.store(false, Ordering::Release);
        }
        true
    }

    fn after_toggle(&self, enabled: bool) {
        let bus = self.reg.bus();
        if !enabled {
            bus.remove_transient(self.reg.id());
        }
        let hidden = self.state.lock().hidden;
        bus.emit(&mut ModuleToggled {
            name: M::INFO.name,
            enabled,
            hidden,
        });
    }
}

struct ModuleVisitor<'a, M>(&'a ModuleInner<M>);

impl<'de, M: Module> Visitor<'de> for ModuleVisitor<'_, M> {
    type Value = Option<bool>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the state and settings of {}", M::INFO.name)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Option<bool>, A::Error> {
        let mut enabled = None;
        while let Some(Identifier(key)) = map.next_key()? {
            match key.as_str() {
                "enabled" => enabled = Some(map.next_value()?),
                "hidden" => self.0.state.lock().hidden = map.next_value()?,
                "bind" => {
                    let mut bind = self.0.state.lock().bind;
                    map.next_value_seed(InPlace {
                        value: &mut bind,
                        field: &BIND,
                    })?;
                    self.0.state.lock().bind = bind;
                }
                key => {
                    let result = self.0.reg.with(|cell, _| -> Result<bool, A::Error> {
                        let module: &mut dyn Value = &mut cell.module;
                        if key == "settings" {
                            map.next_value_seed(InPlace {
                                value: module,
                                field: &Field::ROOT,
                            })?;
                            return Ok(true);
                        }
                        // Settings given inline (the shape of an exported node).
                        let group = module.as_group_mut().expect("modules are groups");
                        match group.field_mut(key) {
                            Some(mut field) => {
                                let meta = field.field();
                                map.next_value_seed(InPlace {
                                    value: field.value_mut(),
                                    field: meta,
                                })?;
                                Ok(true)
                            }
                            None => Ok(false),
                        }
                    });
                    match result {
                        Some(Ok(true)) => {}
                        Some(Ok(false)) => {
                            map.next_value::<IgnoredAny>()?;
                        }
                        Some(Err(e)) => return Err(e),
                        None => {
                            return Err(A::Error::custom(
                                "the module is locked by one of its handlers",
                            ));
                        }
                    }
                }
            }
        }
        Ok(enabled)
    }
}

impl<M: Module> DynModule for ModuleInner<M> {
    fn info(&self) -> &'static ModuleInfo {
        &M::INFO
    }

    fn listener_id(&self) -> ListenerId {
        self.reg.id()
    }

    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    fn is_running(&self) -> bool {
        // Locked by its own handler on this thread: it is running right now.
        self.reg.read().is_none_or(|cell| cell.running())
    }

    fn set_enabled(&self, enabled: bool) {
        match self.reg.with(|cell, _| self.apply_enabled(cell, enabled)) {
            Some(true) => self.after_toggle(enabled),
            Some(false) => {}
            // Locked by one of our own handlers on this thread: apply afterwards.
            None => {
                let this = self.this.clone();
                events::defer(move || {
                    if let Some(this) = this.upgrade() {
                        this.set_enabled(enabled);
                    }
                });
            }
        }
    }

    fn bind(&self) -> Bind {
        self.state.lock().bind
    }

    fn set_bind(&self, bind: Bind) {
        self.state.lock().bind = bind;
    }

    fn is_hidden(&self) -> bool {
        self.state.lock().hidden
    }

    fn set_hidden(&self, hidden: bool) {
        self.state.lock().hidden = hidden;
    }

    fn tag(&self) -> Option<String> {
        self.reg.read()?.module.tag()
    }

    fn settings(&self) -> Option<ReadGuard<'_, dyn Group>> {
        let guard = self.reg.read()?;
        Some(ReadGuard::map(guard, |cell| &cell.module as &dyn Group))
    }

    fn settings_mut(&self) -> Option<WriteGuard<'_, dyn Group>> {
        let guard = self.reg.write()?;
        Some(WriteGuard::map(
            guard,
            |cell| &cell.module as &dyn Group,
            |cell| &mut cell.module as &mut dyn Group,
        ))
    }

    fn default_value(&self, path: &str) -> Option<NodeValue> {
        self.reg.read()?.module.default_value(path)
    }

    fn export(&self) -> Node {
        let (bind, hidden) = {
            let state = self.state.lock();
            (state.bind, state.hidden)
        };
        let mut fields = vec![
            Node::new(BIND.name, None, bind.export(&BIND)),
            Node::new(HIDDEN.name, None, hidden.export(&HIDDEN)),
        ];
        if let Some(cell) = self.reg.read() {
            fields.extend(group::export(&cell.module));
        }
        Node::new(
            M::INFO.name,
            M::INFO.description.map(Into::into),
            NodeValue::Toggle {
                enabled: self.is_enabled(),
                fields,
            },
        )
    }

    fn import(&self, node: &Node) -> Result<(), Error> {
        let values = serde_json::to_value(node.values()).map_err(|e| Error {
            path: String::new(),
            message: e.to_string(),
        })?;
        configuration::track_path(values, |de| self.deserialize_in_place(de))
    }

    fn with_serialize(&self, f: &mut dyn FnMut(&dyn erased_serde::Serialize)) -> bool {
        let (bind, hidden) = {
            let state = self.state.lock();
            (state.bind, state.hidden)
        };
        let enabled = self.is_enabled();
        let Some(cell) = self.reg.read() else {
            return false;
        };
        f(&ModuleData {
            enabled,
            bind,
            hidden,
            settings: &cell.module,
        });
        true
    }

    fn deserialize_in_place(
        &self,
        deserializer: &mut dyn erased_serde::Deserializer<'_>,
    ) -> Result<(), erased_serde::Error> {
        let enabled = deserializer.deserialize_struct(
            "Module",
            &["enabled", "bind", "hidden", "settings"],
            ModuleVisitor(self),
        )?;
        if let Some(enabled) = enabled {
            self.set_enabled(enabled);
        }
        Ok(())
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync> {
        self
    }
}

/// A typed handle to a registered module. Derefs to [`DynModule`] for the untyped API.
pub struct ModuleHandle<M>(Arc<ModuleInner<M>>);

impl<M> Clone for ModuleHandle<M> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<M: Module> ModuleHandle<M> {
    pub(crate) fn from_dyn(module: Arc<dyn DynModule>) -> Option<Self> {
        module.into_any().downcast().ok().map(Self)
    }

    /// Shared access to the module until the guard is dropped:
    /// `fly.read()?.speed`. Readers on other threads do not block each other. `None`
    /// when called from one of its own handlers (use the `self` you have there).
    pub fn read(&self) -> Option<ReadGuard<'_, M>> {
        let guard = self.0.reg.read()?;
        Some(ReadGuard::map(guard, |cell| &cell.module))
    }

    /// Exclusive access to the module until the guard is dropped:
    /// `fly.write()?.speed = 2.0`. `None` like [`read`](Self::read).
    pub fn write(&self) -> Option<WriteGuard<'_, M>> {
        let guard = self.0.reg.write()?;
        Some(WriteGuard::map(
            guard,
            |cell| &cell.module,
            |cell| &mut cell.module,
        ))
    }

    /// Exclusive access for `f`. `None` like [`read`](Self::read).
    pub fn with<R>(&self, f: impl FnOnce(&mut M) -> R) -> Option<R> {
        self.0.reg.with(|cell, _| f(&mut cell.module))
    }

    /// Like [`with`](Self::with), with a context for adding (transient) hooks.
    pub fn with_ctx<R>(&self, f: impl FnOnce(&mut M, &mut events::Ctx<'_, M>) -> R) -> Option<R> {
        self.0
            .reg
            .with(|cell, _| f(&mut cell.module, &mut self.0.module.ctx()))
    }

    pub fn as_dyn(&self) -> Arc<dyn DynModule> {
        self.0.clone()
    }
}

impl<M: Module> std::ops::Deref for ModuleHandle<M> {
    type Target = dyn DynModule;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl<M: Module> fmt::Debug for ModuleHandle<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModuleHandle")
            .field("name", &M::INFO.name)
            .field("enabled", &self.is_enabled())
            .finish()
    }
}

/// Collected by [`#[module]`](macro@crate::module); see [`ModuleManager::with_registered`].
#[derive(Debug)]
pub struct Registrar {
    register: fn(&ModuleManager),
}

fn register_default<M: Module>(manager: &ModuleManager) {
    manager.register(M::default());
}

impl Registrar {
    pub const fn of<M: Module>() -> Self {
        Self {
            register: register_default::<M>,
        }
    }
}

inventory::collect!(Registrar);

type Modules = Vec<Arc<dyn DynModule>>;

/// A snapshot of the registered modules, sorted by name.
pub type ModuleList = Arc<[Arc<dyn DynModule>]>;

/// Serializes modules as a map from name to state and settings.
struct ModulesSer<'a>(&'a [Arc<dyn DynModule>]);

impl Serialize for ModulesSer<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for module in self.0 {
            let mut result = Ok(());
            let unlocked = module
                .with_serialize(&mut |data| result = map.serialize_entry(module.name(), data));
            if !unlocked {
                return Err(S::Error::custom(format!(
                    "{} is locked by one of its handlers",
                    module.name()
                )));
            }
            result?;
        }
        map.end()
    }
}

struct ModuleSeed<'a>(&'a dyn DynModule);

impl<'de> DeserializeSeed<'de> for ModuleSeed<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        let mut erased = <dyn erased_serde::Deserializer>::erase(deserializer);
        self.0
            .deserialize_in_place(&mut erased)
            .map_err(D::Error::custom)
    }
}

struct ModulesVisitor<'a>(&'a [Arc<dyn DynModule>]);

impl<'de> Visitor<'de> for ModulesVisitor<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map of modules")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(name) = map.next_key::<String>()? {
            match find_in(self.0, &name) {
                Some(module) => map.next_value_seed(ModuleSeed(&**module))?,
                None => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(())
    }
}

fn deserialize_modules(
    modules: &mut Modules,
    deserializer: &mut dyn erased_serde::Deserializer<'_>,
) -> Result<(), erased_serde::Error> {
    deserializer.deserialize_map(ModulesVisitor(modules))
}

/// By name first, then by alias, ignoring ASCII case.
fn find_in<'a>(modules: &'a [Arc<dyn DynModule>], name: &str) -> Option<&'a Arc<dyn DynModule>> {
    modules
        .iter()
        .find(|m| m.name().eq_ignore_ascii_case(name))
        .or_else(|| modules.iter().find(|m| m.info().is_named(name)))
}

/// A press of a [`BindAction::Smart`](crate::BindAction::Smart) bind, until its release.
#[derive(Debug, Clone, Copy)]
enum Smart {
    /// Keyboard: pressed while the module was enabled / disabled.
    Pending { was_enabled: bool },
    /// Keyboard: repeats arrived, so the key is held.
    Holding,
    /// Mouse buttons do not repeat: decided by how long the button was held.
    Mouse { was_enabled: bool, since: Instant },
}

#[derive(Default)]
struct Registry {
    list: ModuleList,
    by_type: HashMap<TypeId, Arc<dyn DynModule>>,
}

pub(crate) struct Shared {
    bus: EventBus,
    registry: RwLock<Registry>,
    smart: Mutex<HashMap<&'static str, Smart>>,
}

/// Owns the modules; LiquidBounce's `ModuleManager`.
///
/// A cheap, cloneable handle (like [`EventBus`]): share it with whatever needs modules.
/// Handlers reach it through [`ModuleCtx::modules`](crate::ModuleCtx::modules).
///
/// ```
/// use module::events::{Ctx, Event};
/// use module::{Bind, Input, InputAction, Module, ModuleCtx, ModuleManager, module};
///
/// #[derive(Event)]
/// struct Tick;
///
/// #[module(category = World, bind = Bind::key(71))]
/// struct Scaffold {}
/// impl Module for Scaffold {}
///
/// #[module(category = Combat, listen(Tick))]
/// struct KillAura {
///     #[config(skip)]
///     paused: bool,
/// }
/// impl Module for KillAura {}
/// impl module::events::Handler<Tick> for KillAura {
///     fn handle(&mut self, _: &mut Tick, cx: &mut Ctx<'_, Self>) {
///         // Like `ModuleScaffold.running` in LiquidBounce.
///         let modules = cx.modules().unwrap();
///         self.paused = modules.get::<Scaffold>().is_some_and(|s| s.is_running());
///     }
/// }
///
/// let modules = ModuleManager::with_registered(Default::default());
/// modules.get::<KillAura>().unwrap().enable();
/// modules.handle_input(Input::key(71, InputAction::Press));
/// modules.bus().emit(&mut Tick);
/// assert_eq!(modules.with_mut::<KillAura, _>(|aura| aura.paused), Some(true));
/// ```
#[derive(Clone)]
pub struct ModuleManager(Arc<Shared>);

impl fmt::Debug for ModuleManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModuleManager")
            .field(
                "modules",
                &self.modules().iter().map(|m| m.name()).collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// How long a [`BindAction::Smart`] mouse button must be held to act as a hold
/// (LiquidBounce's `SMART_MOUSE_HOLD_THRESHOLD_MS`).
pub const SMART_MOUSE_HOLD: Duration = Duration::from_millis(200);

impl ModuleManager {
    /// An empty manager.
    pub fn new(bus: EventBus) -> Self {
        Self(Arc::new(Shared {
            bus,
            registry: RwLock::default(),
            smart: Mutex::default(),
        }))
    }

    /// A manager with every [`#[module]`](macro@crate::module) in the binary registered.
    pub fn with_registered(bus: EventBus) -> Self {
        let manager = Self::new(bus);
        manager.register_all();
        manager
    }

    /// Registers every [`#[module]`](macro@crate::module) that is not registered yet.
    pub fn register_all(&self) {
        for registrar in inventory::iter::<Registrar> {
            (registrar.register)(self);
        }
    }

    pub fn bus(&self) -> &EventBus {
        &self.0.bus
    }

    /// Registers a module (a no-op returning the existing handle if a module of this
    /// type is registered already), then calls
    /// [`on_registered`](Module::on_registered) and enables it if it is enabled by
    /// default.
    ///
    /// # Panics
    /// If another module has the same name (ignoring ASCII case).
    pub fn register<M: Module>(&self, module: M) -> ModuleHandle<M> {
        if let Some(existing) = self.get::<M>() {
            return existing;
        }
        assert!(
            self.find(M::INFO.name).is_none(),
            "a module named `{}` is registered already",
            M::INFO.name
        );
        let reg = self.0.bus.register(ModuleCell {
            enabled: false,
            module,
        });
        let module = reg.handle().child(
            |cell: &mut ModuleCell<M>| Some(&mut cell.module),
            M::running,
        );
        let manager = Arc::downgrade(&self.0);
        let inner = Arc::new_cyclic(|this: &Weak<ModuleInner<M>>| {
            let as_dyn: Weak<dyn DynModule> = this.clone();
            ModuleInner {
                reg,
                module,
                enabled: AtomicBool::new(false),
                state: Mutex::new(State {
                    bind: M::INFO.bind,
                    hidden: M::INFO.hidden,
                }),
                this: this.clone(),
                module_ref: Arc::new(ModuleRef {
                    module: as_dyn,
                    manager,
                }),
            }
        });
        let data: Weak<dyn Any + Send + Sync> =
            Arc::downgrade(&inner.module_ref) as Weak<ModuleRef>;
        inner.reg.set_owner_data(data);

        // Insert first, so the hooks below can already find the module.
        {
            let mut registry = self.0.registry.write();
            let name = M::INFO.name.to_ascii_lowercase();
            let mut list = registry.list.to_vec();
            let at = list.partition_point(|m| m.name().to_ascii_lowercase() < name);
            list.insert(at, inner.clone());
            registry.list = list.into();
            registry.by_type.insert(TypeId::of::<M>(), inner.clone());
        }

        inner
            .reg
            .with(|cell, _| cell.module.on_registered(&mut inner.module.ctx()));
        if M::INFO.enabled {
            inner.set_enabled(true);
        }
        ModuleHandle(inner)
    }

    /// The module of type `M`.
    pub fn get<M: Module>(&self) -> Option<ModuleHandle<M>> {
        let module = self
            .0
            .registry
            .read()
            .by_type
            .get(&TypeId::of::<M>())?
            .clone();
        ModuleHandle::from_dyn(module)
    }

    /// Locks the module of type `M`; see [`ModuleHandle::with`].
    pub fn with_mut<M: Module, R>(&self, f: impl FnOnce(&mut M) -> R) -> Option<R> {
        self.get::<M>()?.with(f)
    }

    pub fn with<M: Module, R>(&self, f: impl FnOnce(&M) -> R) -> Option<R> {
        self.get::<M>().and_then(|m| m.read().map(|m| f(&m)))
    }

    pub fn is_running_with<M: Module, R>(&self, f: impl FnOnce(&M) -> R) -> Option<R> {
        self.get::<M>()
            .and_then(|m| m.is_running().then(|| m.read().map(|m| f(&m))).flatten())
    }

    /// Whether the module of type `M` is [running](DynModule::is_running)
    pub fn is_running<M: Module>(&self) -> bool {
        self.get::<M>().is_some_and(|m| m.is_running())
    }

    /// Whether the module of type `M` is [running](DynModule::is_running) and matches
    /// `f`; for code outside of the module that depends on its state, like LiquidBounce's
    /// `ModuleSprint.running && ...`. `false` if it is locked by one of its own handlers.
    ///
    /// The type of `f`'s argument picks the module:
    /// `modules.is_running_and(|fly: &Fly| fly.speed > 1.0)`.
    pub fn is_running_and<M: Module>(&self, f: impl FnOnce(&M) -> bool) -> bool {
        self.get::<M>()
            .is_some_and(|module| module.is_running() && module.read().is_some_and(|m| f(&m)))
    }

    /// Finds a module by name or alias, ignoring ASCII case.
    pub fn find(&self, name: &str) -> Option<Arc<dyn DynModule>> {
        find_in(&self.modules(), name).cloned()
    }

    /// The registered modules, sorted by name. A snapshot: modules registered later are
    /// not in it.
    pub fn modules(&self) -> ModuleList {
        self.0.registry.read().list.clone()
    }

    /// Iterates over a [snapshot](Self::modules) of the modules.
    pub fn iter(&self) -> impl Iterator<Item = Arc<dyn DynModule>> + use<> {
        let list = self.modules();
        (0..list.len()).map(move |i| list[i].clone())
    }

    pub fn by_category(&self, category: Category) -> impl Iterator<Item = Arc<dyn DynModule>> {
        self.iter().filter(move |m| m.info().category == category)
    }

    pub fn enabled(&self) -> impl Iterator<Item = Arc<dyn DynModule>> {
        self.iter().filter(|m| m.is_enabled())
    }

    /// Number of registered modules.
    pub fn len(&self) -> usize {
        self.0.registry.read().list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Disables and unregisters the module of type `M`; LiquidBounce's `removeModule`.
    /// Returns whether it was registered.
    pub fn unregister<M: Module>(&self) -> bool {
        let removed = {
            let mut registry = self.0.registry.write();
            let Some(module) = registry.by_type.remove(&TypeId::of::<M>()) else {
                return false;
            };
            registry.list = registry
                .list
                .iter()
                .filter(|m| !Arc::ptr_eq(m, &module))
                .cloned()
                .collect();
            module
        };
        self.drop_module(&removed);
        true
    }

    /// Disables and unregisters every module.
    pub fn unregister_all(&self) {
        let list = std::mem::take(&mut *self.0.registry.write()).list;
        for module in list.iter() {
            self.drop_module(module);
        }
    }

    fn drop_module(&self, module: &Arc<dyn DynModule>) {
        module.disable();
        self.0.smart.lock().remove(module.name());
        self.0.bus.unsubscribe_listener(module.listener_id());
    }

    /// Applies a key or mouse button event to the module binds; LiquidBounce's
    /// keyboard and mouse handlers.
    ///
    /// * [`Toggle`](BindAction::Toggle): a press toggles.
    /// * [`Hold`](BindAction::Hold): a press enables, the release disables.
    /// * [`Smart`](BindAction::Smart): a tap toggles; holding (keyboard repeats, or a
    ///   mouse button held for [`SMART_MOUSE_HOLD`]) enables until the release.
    ///
    /// Pass presses only while no screen is open, but always pass releases, so held
    /// modules get disabled again.
    pub fn handle_input(&self, input: Input) {
        let modules = self.modules();
        let bound = modules
            .iter()
            .filter(|m| !m.info().not_activatable)
            .filter_map(|m| {
                let bind = m.bind();
                bind.matches(&input).then_some((m, bind.action))
            });
        for (module, action) in bound {
            let name = module.name();
            match (input.action, action) {
                (InputAction::Press, BindAction::Toggle) => module.toggle(),
                (InputAction::Press, BindAction::Hold) => module.enable(),
                (InputAction::Release, BindAction::Hold) => module.disable(),
                (InputAction::Press, BindAction::Smart) => {
                    let was_enabled = module.is_enabled();
                    let state = match input.device {
                        InputDevice::Keyboard => Smart::Pending { was_enabled },
                        InputDevice::Mouse => Smart::Mouse {
                            was_enabled,
                            since: Instant::now(),
                        },
                    };
                    self.0.smart.lock().insert(name, state);
                    module.enable();
                }
                (InputAction::Repeat, BindAction::Smart) => {
                    if let Some(state) = self.0.smart.lock().get_mut(name) {
                        *state = Smart::Holding;
                    }
                }
                (InputAction::Release, BindAction::Smart) => {
                    let state = self.0.smart.lock().remove(name);
                    match state {
                        Some(Smart::Pending { was_enabled }) => module.set_enabled(!was_enabled),
                        Some(Smart::Holding) => module.disable(),
                        Some(Smart::Mouse { was_enabled, since }) => {
                            let held = since.elapsed() >= SMART_MOUSE_HOLD;
                            module.set_enabled(!held && !was_enabled);
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Disables every module marked `#[module(disable_on_quit)]`; call it when the
    /// player leaves a world (LiquidBounce's `DisconnectEvent` handler).
    pub fn on_disconnect(&self) {
        for module in self.iter().filter(|m| m.info().disable_on_quit) {
            module.disable();
        }
    }

    /// Every module's state and settings with [postbag](configuration::binary): a map
    /// from module name to `{enabled, bind, hidden, settings}`.
    pub fn save(&self) -> Result<Vec<u8>, Error> {
        binary::to_bytes(&ModulesSer(&self.modules()))
    }

    /// Loads what [`save`](Self::save) wrote, in place. Unknown modules and fields are
    /// skipped, missing ones are left alone.
    pub fn load(&self, bytes: &[u8]) -> Result<(), Error> {
        binary::load_with(bytes, self.modules().to_vec(), deserialize_modules).1
    }

    /// Applies a map of module name to values from any serde input (e.g. a partial
    /// JSON document from an API); settings may be nested under `settings` or inline.
    pub fn update<'de, D: Deserializer<'de>>(&self, deserializer: D) -> Result<(), Error> {
        configuration::track_path(deserializer, |de| {
            deserialize_modules(&mut self.modules().to_vec(), de)
        })
    }

    /// The schema of every module, for an API.
    pub fn export(&self) -> Vec<Node> {
        self.iter().map(|m| m.export()).collect()
    }

    /// Applies module nodes by name (or alias).
    pub fn import(&self, nodes: &[Node]) -> Result<(), Error> {
        for node in nodes {
            let module = self.find(&node.name).ok_or_else(|| Error {
                path: node.name.clone(),
                message: "unknown module".into(),
            })?;
            module.import(node).map_err(|e| Error {
                path: format!("{}.{}", node.name, e.path),
                ..e
            })?;
        }
        Ok(())
    }
}

/// Serializes like [`save`](ModuleManager::save), into any serde format (e.g. JSON).
impl Serialize for ModuleManager {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ModulesSer(&self.modules()).serialize(serializer)
    }
}
