use std::any::Any;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use configuration::{
    ConfigErrors, ErrorKind, Errors, Field, Group, Kind, Node, NodeValue, Value, codec, group,
    key_of,
};
use events::{EventBus, EventListener, Handle, ListenerId, Registration, Subscriber};
use parking_lot::Mutex;

use crate::{Bind, DynModule, Module, ModuleInfo, ModuleToggled};

/// What the bus owns: the module plus the state its handlers depend on.
struct ModuleCell<M> {
    enabled: bool,
    module: M,
}

impl<M: Module> EventListener for ModuleCell<M> {
    fn running(&self) -> bool {
        (self.enabled || M::INFO.not_activatable)
            && self.module.should_run()
            && self.module.is_active()
    }

    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child(|cell| Some(&mut cell.module), |_| true, M::subscribe_hooks);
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

static BIND: Field = Field::new("bind", key_of("bind"));
static HIDDEN: Field = Field::new("hidden", key_of("hidden"));
const SETTINGS_KEY: u16 = key_of("settings");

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
        let state = self.state.lock();
        let mut fields = vec![
            Node {
                name: BIND.name.into(),
                description: None,
                value: state.bind.export(&BIND),
            },
            Node {
                name: HIDDEN.name.into(),
                description: None,
                value: state.hidden.export(&HIDDEN),
            },
        ];
        drop(state);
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

    fn import(&self, node: &Node) -> Result<(), ConfigErrors> {
        let mut errors = Errors::new();
        errors.scope(M::INFO.name, |errors| {
            let (enabled, fields) = match &node.value {
                NodeValue::Toggle { enabled, fields } => (Some(*enabled), fields.as_slice()),
                NodeValue::Group { fields } => (None, fields.as_slice()),
                other => return errors.mismatch(Kind::Toggle, other),
            };
            let (state, settings): (Vec<_>, Vec<_>) = fields
                .iter()
                .cloned()
                .partition(|n| n.name == BIND.name || n.name == HIDDEN.name);
            {
                let mut s = self.state.lock();
                for node in &state {
                    errors.scope(&node.name, |errors| {
                        if node.name == BIND.name {
                            s.bind.import(&node.value, &BIND, errors);
                        } else {
                            s.hidden.import(&node.value, &HIDDEN, errors);
                        }
                    });
                }
            }
            if self
                .reg
                .with(|cell, _| group::import(&mut cell.module, &settings, errors))
                .is_none()
            {
                errors.push(ErrorKind::Locked);
            }
            if let Some(enabled) = enabled {
                self.set_enabled(enabled);
            }
        });
        errors.into_result()
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(self.is_enabled()));
        let state = self.state.lock();
        codec::write_record(out, BIND.key, |out| state.bind.encode(out));
        codec::write_record(out, HIDDEN.key, |out| state.hidden.encode(out));
        drop(state);
        self.reg
            .with(|cell, _| codec::write_record(out, SETTINGS_KEY, |out| cell.module.encode(out)));
    }

    fn decode(&self, bytes: &[u8], errors: &mut Errors) {
        let Some((&enabled, rest)) = bytes.split_first() else {
            return errors.push(ErrorKind::UnexpectedEof);
        };
        for record in codec::records(rest) {
            let (key, payload) = match record {
                Ok(record) => record,
                Err(kind) => return errors.push(kind),
            };
            if key == BIND.key {
                errors.scope("bind", |e| self.state.lock().bind.decode(payload, &BIND, e));
            } else if key == HIDDEN.key {
                errors.scope("hidden", |e| {
                    self.state.lock().hidden.decode(payload, &HIDDEN, e)
                });
            } else if key == SETTINGS_KEY {
                let decoded = self
                    .reg
                    .with(|cell, _| cell.module.decode(payload, &Field::ROOT, errors));
                if decoded.is_none() {
                    errors.push(ErrorKind::Locked);
                }
            }
        }
        self.set_enabled(enabled == 1);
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

/// Collected by [`#[module]`](crate::module); see [`ModuleManager::with_registered`].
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

/// Owns the modules; LiquidBounce's `ModuleManager`.
pub struct ModuleManager {
    bus: EventBus,
    modules: Vec<Arc<dyn DynModule>>,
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

/// Stable 4-byte key of a module in [`ModuleManager::save`].
fn module_key(name: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in name.bytes() {
        hash ^= u32::from(byte.to_ascii_lowercase());
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

impl ModuleManager {
    /// An empty manager.
    pub fn new(bus: EventBus) -> Self {
        Self {
            bus,
            modules: Vec::new(),
        }
    }

    /// A manager with every [`#[module]`](crate::module) in the binary registered.
    pub fn with_registered(bus: EventBus) -> Self {
        let mut manager = Self::new(bus);
        manager.register_all();
        manager
    }

    /// Registers every [`#[module]`](crate::module) that is not registered yet.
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
        let module = reg
            .handle()
            .child(|cell: &mut ModuleCell<M>| Some(&mut cell.module), |_| true);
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

        let at = self
            .modules
            .partition_point(|m| m.name().to_ascii_lowercase() < M::INFO.name.to_ascii_lowercase());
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

    /// Every module's state and settings in the binary [`codec`] format: a header, then
    /// `[module key: u32 LE][len: varint][module payload]` per module.
    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&codec::MAGIC);
        out.push(codec::VERSION);
        for module in &self.modules {
            out.extend_from_slice(&module_key(module.name()).to_le_bytes());
            codec::write_framed(&mut out, |out| module.encode(out));
        }
        out
    }

    /// Loads what [`save`](Self::save) wrote. Unknown modules are skipped, modules
    /// missing from `bytes` are left alone.
    pub fn load(&self, bytes: &[u8]) -> Result<(), ConfigErrors> {
        let mut errors = Errors::new();
        let mut input = match bytes.split_first_chunk::<4>() {
            Some((magic, [version, rest @ ..]))
                if *magic == codec::MAGIC && *version == codec::VERSION =>
            {
                rest
            }
            Some((magic, [version, ..])) if *magic == codec::MAGIC => {
                errors.push(ErrorKind::UnsupportedVersion(*version));
                return errors.into_result();
            }
            _ => {
                errors.push(ErrorKind::BadHeader);
                return errors.into_result();
            }
        };
        while let Some((key, rest)) = input.split_first_chunk::<4>() {
            let key = u32::from_le_bytes(*key);
            input = rest;
            let Some(payload) = codec::read_framed(&mut input) else {
                errors.push(ErrorKind::UnexpectedEof);
                break;
            };
            if let Some(module) = self.modules.iter().find(|m| module_key(m.name()) == key) {
                errors.scope(module.name(), |errors| module.decode(payload, errors));
            }
        }
        if !input.is_empty() {
            errors.push(ErrorKind::UnexpectedEof);
        }
        errors.into_result()
    }

    /// The schema of every module, for an API.
    pub fn export(&self) -> Vec<Node> {
        self.modules.iter().map(|m| m.export()).collect()
    }

    /// Applies module nodes by name; nodes of unknown modules are errors.
    pub fn import(&self, nodes: &[Node]) -> Result<(), ConfigErrors> {
        let mut all = Vec::new();
        for node in nodes {
            match self.find(&node.name) {
                Some(module) => {
                    if let Err(errors) = module.import(node) {
                        all.extend(errors.0);
                    }
                }
                None => all.push(configuration::ConfigError {
                    path: String::new(),
                    kind: ErrorKind::UnknownField(node.name.clone()),
                }),
            }
        }
        if all.is_empty() {
            Ok(())
        } else {
            Err(ConfigErrors(all))
        }
    }
}
