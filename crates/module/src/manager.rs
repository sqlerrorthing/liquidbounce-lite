use std::any::Any;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use configuration::{
    Error, Field, Group, Identifier, InPlace, Node, NodeValue, Value, binary, group,
};
use events::{EventBus, EventListener, Handle, ListenerId, Registration, Subscriber};
use parking_lot::Mutex;
use serde::de::{DeserializeSeed, Error as _, IgnoredAny, MapAccess, Visitor};
use serde::ser::{Error as _, SerializeMap};
use serde::{Deserializer, Serialize, Serializer};

use crate::{Bind, DynModule, Module, ModuleInfo, ModuleToggled};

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
}

struct State {
    bind: Bind,
    hidden: bool,
}

/// Lets a [`Ctx`](events::Ctx) find its module without knowing the module type.
pub(crate) struct ModuleRef(Weak<dyn DynModule>);

impl ModuleRef {
    pub(crate) fn get(&self) -> Option<Arc<dyn DynModule>> {
        self.0.upgrade()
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
        bus.emit(&mut ModuleToggled {
            name: M::INFO.name,
            enabled,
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
        self.reg.with(|cell, _| cell.module.tag()).flatten()
    }

    fn with_settings(&self, f: &mut dyn FnMut(&mut dyn Group)) -> bool {
        self.reg.with(|cell, _| f(&mut cell.module)).is_some()
    }

    fn export(&self) -> Node {
        let (bind, hidden) = {
            let state = self.state.lock();
            (state.bind, state.hidden)
        };
        let mut fields = vec![
            Node {
                name: BIND.name.into(),
                description: None,
                value: bind.export(&BIND),
            },
            Node {
                name: HIDDEN.name.into(),
                description: None,
                value: hidden.export(&HIDDEN),
            },
        ];
        self.reg
            .with(|cell, _| fields.extend(group::export(&cell.module)));
        Node {
            name: M::INFO.name.into(),
            description: M::INFO.description.map(Into::into),
            value: NodeValue::Toggle {
                enabled: self.is_enabled(),
                fields,
            },
        }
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
        self.reg
            .with(|cell, _| {
                f(&ModuleData {
                    enabled,
                    bind,
                    hidden,
                    settings: &cell.module,
                })
            })
            .is_some()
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

    /// Locks the module. `None` when called from one of its own handlers (use the
    /// `&mut self` you have there).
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
    register: fn(&mut ModuleManager),
}

fn register_default<M: Module>(manager: &mut ModuleManager) {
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
            let module = self
                .0
                .iter()
                .find(|m| m.name() == name)
                .or_else(|| self.0.iter().find(|m| m.info().is_named(&name)));
            match module {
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

/// Owns the modules; LiquidBounce's `ModuleManager`.
pub struct ModuleManager {
    bus: EventBus,
    modules: Modules,
}

impl fmt::Debug for ModuleManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModuleManager")
            .field(
                "modules",
                &self.modules.iter().map(|m| m.name()).collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl ModuleManager {
    /// An empty manager.
    pub fn new(bus: EventBus) -> Self {
        Self {
            bus,
            modules: Vec::new(),
        }
    }

    /// A manager with every [`#[module]`](macro@crate::module) in the binary registered.
    pub fn with_registered(bus: EventBus) -> Self {
        let mut manager = Self::new(bus);
        manager.register_all();
        manager
    }

    /// Registers every [`#[module]`](macro@crate::module) that is not registered yet.
    pub fn register_all(&mut self) {
        for registrar in inventory::iter::<Registrar> {
            (registrar.register)(self);
        }
    }

    pub fn bus(&self) -> &EventBus {
        &self.bus
    }

    /// Registers a module (a no-op returning the existing handle if a module of this
    /// type is registered already).
    ///
    /// # Panics
    /// If another module has the same name (ignoring ASCII case).
    pub fn register<M: Module>(&mut self, module: M) -> ModuleHandle<M> {
        if let Some(existing) = self.get::<M>() {
            return existing;
        }
        assert!(
            self.find(M::INFO.name).is_none(),
            "a module named `{}` is registered already",
            M::INFO.name
        );
        let reg = self.bus.register(ModuleCell {
            enabled: false,
            module,
        });
        let module = reg.handle().child(
            |cell: &mut ModuleCell<M>| Some(&mut cell.module),
            M::running,
        );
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
                module_ref: Arc::new(ModuleRef(as_dyn)),
            }
        });
        let data: Weak<dyn Any + Send + Sync> =
            Arc::downgrade(&inner.module_ref) as Weak<ModuleRef>;
        inner.reg.set_owner_data(data);
        inner
            .reg
            .with(|cell, _| cell.module.on_registered(&mut inner.module.ctx()));
        if M::INFO.enabled {
            inner.set_enabled(true);
        }

        let name = M::INFO.name.to_ascii_lowercase();
        let at = self
            .modules
            .partition_point(|m| m.name().to_ascii_lowercase() < name);
        self.modules.insert(at, inner.clone());
        ModuleHandle(inner)
    }

    pub fn get<M: Module>(&self) -> Option<ModuleHandle<M>> {
        self.modules
            .iter()
            .find_map(|m| ModuleHandle::from_dyn(m.clone()))
    }

    /// Finds a module by name or alias, ignoring ASCII case.
    pub fn find(&self, name: &str) -> Option<&Arc<dyn DynModule>> {
        self.modules
            .iter()
            .find(|m| m.name().eq_ignore_ascii_case(name))
            .or_else(|| self.modules.iter().find(|m| m.info().is_named(name)))
    }

    /// All modules, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn DynModule>> {
        self.modules.iter()
    }

    pub fn by_category(
        &self,
        category: crate::Category,
    ) -> impl Iterator<Item = &Arc<dyn DynModule>> {
        self.modules
            .iter()
            .filter(move |m| m.info().category == category)
    }

    pub fn enabled(&self) -> impl Iterator<Item = &Arc<dyn DynModule>> {
        self.modules.iter().filter(|m| m.is_enabled())
    }

    /// Disables and unregisters every module.
    pub fn unregister_all(&mut self) {
        for module in self.modules.drain(..) {
            module.disable();
            self.bus.unsubscribe_listener(module.listener_id());
        }
    }

    /// Every module's state and settings with [postbag](configuration::binary): a map
    /// from module name to `{enabled, bind, hidden, settings}`.
    pub fn save(&self) -> Result<Vec<u8>, Error> {
        binary::to_bytes(&ModulesSer(&self.modules))
    }

    /// Loads what [`save`](Self::save) wrote, in place. Unknown modules and fields are
    /// skipped, missing ones are left alone.
    pub fn load(&self, bytes: &[u8]) -> Result<(), Error> {
        binary::load_with(bytes, self.modules.clone(), deserialize_modules).1
    }

    /// Serializes like [`save`](Self::save) into any serde format (e.g. JSON).
    pub fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ModulesSer(&self.modules).serialize(serializer)
    }

    /// Applies a map of module name to values from any serde input (e.g. a partial
    /// JSON document from an API); settings may be nested under `settings` or inline.
    pub fn update<'de, D: Deserializer<'de>>(&self, deserializer: D) -> Result<(), Error> {
        configuration::track_path(deserializer, |de| {
            deserialize_modules(&mut self.modules.clone(), de)
        })
    }

    /// The schema of every module, for an API.
    pub fn export(&self) -> Vec<Node> {
        self.modules.iter().map(|m| m.export()).collect()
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
