//! Client modules, a Rust take on LiquidBounce's `ClientModule` / `ModuleManager`.
//!
//! A module is a config struct (`#[derive(Config)]` is added for you) annotated with
//! [`#[module]`](macro@module), plus an `impl Module` that overrides the lifecycle hooks it
//! needs. The attribute registers the module: [`ModuleManager::with_registered`]
//! creates every annotated module, from any crate linked into the binary.
//!
//! ```
//! use module::events::{Ctx, Event, Handler};
//! use module::{Module, ModuleManager, module};
//!
//! #[derive(Event)]
//! struct Tick;
//!
//! /// Lets you fly.
//! #[module(category = Movement, listen(Tick), aliases("Flight"))]
//! struct Fly {
//!     #[config(range = 0.1..=5.0, default = 1.0)]
//!     speed: f32,
//!     #[config(skip)]
//!     ticks: u32,
//! }
//!
//! impl Module for Fly {
//!     fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
//!         self.ticks = 0;
//!         // Transient hook: dropped again when the module is disabled.
//!         cx.once::<Tick>(|this, _, _| this.speed *= 2.0);
//!     }
//! }
//!
//! impl Handler<Tick> for Fly {
//!     fn handle(&mut self, _: &mut Tick, _: &mut Ctx<'_, Self>) {
//!         self.ticks += 1;
//!     }
//! }
//!
//! let manager = ModuleManager::with_registered(Default::default());
//! let fly = manager.get::<Fly>().unwrap();
//! assert_eq!(fly.info().description, Some("Lets you fly."));
//! fly.enable();
//! manager.bus().emit(&mut Tick);
//! assert_eq!(fly.with(|fly| (fly.ticks, fly.speed)), Some((1, 2.0)));
//! assert!(manager.find("flight").is_some());
//! ```

extern crate self as module;

mod input;
mod manager;

use std::any::Any;
use std::sync::Arc;

pub use configuration::{self, Key, keys};
use configuration::{Config, Error, Group, Node, NodeValue};
pub use events;

use events::{Ctx, Event, EventBus, ListenerId, ReadGuard, WriteGuard};
/// [`events::handlers`] with this crate's path to `events`: `#[on]` methods of a module
/// become its hooks, subscribed by [`#[module]`](macro@module) without further setup.
pub use macros::module_handlers as handlers;

pub use input::{Input, InputAction, InputDevice};
pub use manager::{ModuleHandle, ModuleList, ModuleManager, Registrar, SMART_MOUSE_HOLD};

/// Marks a struct as a module and registers it.
///
/// ```text
/// #[module(
///     category = Movement,            // required, a `Category` variant
///     name = "Fly",                   // defaults to the struct name
///     description = "...",            // defaults to the doc comment
///     aliases("Flight", "Fly2"),
///     enabled,                        // enabled by default
///     hidden,                         // hidden from the array list by default
///     bind = Bind::key(keys::F),           // default key bind
///     not_activatable,                // a settings-only module that cannot be toggled
///     disable_on_quit,                // disabled by `ModuleManager::on_disconnect`
///     tag = "mode",                   // array-list tag: the value at this path
///     listen(Tick, Packet),           // subscribe these `Handler<E>` impls
/// )]
/// ```
///
/// The struct gets `#[derive(Config)]`, so fields take `#[config(...)]` attributes
/// (write `#[config(...)]` if `config` is ambiguous in scope, e.g. in doc tests).
/// It also needs `impl Module for Struct {}` and `Default` comes from the derive.
pub use macros::module;

#[doc(hidden)]
pub mod __private {
    pub use configuration;
    pub use inventory;
    pub use macros::Config;
}

/// Module categories, as in LiquidBounce's click GUI. [`Custom`](Category::Custom)
/// adds your own (`#[module(category = Custom("Scripts"))]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Combat,
    Player,
    Movement,
    Render,
    World,
    Misc,
    Exploit,
    Fun,
    Client,
    Custom(&'static str),
}

impl Category {
    /// The built-in categories.
    pub const ALL: [Category; 9] = [
        Self::Combat,
        Self::Player,
        Self::Movement,
        Self::Render,
        Self::World,
        Self::Misc,
        Self::Exploit,
        Self::Fun,
        Self::Client,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Combat => "Combat",
            Self::Player => "Player",
            Self::Movement => "Movement",
            Self::Render => "Render",
            Self::World => "World",
            Self::Misc => "Misc",
            Self::Exploit => "Exploit",
            Self::Fun => "Fun",
            Self::Client => "Client",
            Self::Custom(name) => name,
        }
    }
}

impl std::fmt::Display for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What a bind does with its module; LiquidBounce's `InputBind.BindAction`.
#[derive(configuration::Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindAction {
    /// Every press toggles the module.
    Toggle,
    /// Enabled while the key is held.
    Hold,
    /// A tap toggles, holding enables until the key is released.
    Smart,
}

/// A key or mouse button bound to a module. `key` is one of the [`keys`],
/// `-1` for none.
#[derive(configuration::Config, Debug, Clone, Copy, PartialEq, Eq)]
#[config(no_default)]
pub struct Bind {
    pub device: InputDevice,
    pub key: i32,
    pub action: BindAction,
}

impl Bind {
    pub const NONE: Bind = Bind::key(-1);

    /// A keyboard key that toggles.
    pub const fn key(key: i32) -> Self {
        Self {
            device: InputDevice::Keyboard,
            key,
            action: BindAction::Toggle,
        }
    }

    /// A mouse button that toggles.
    pub const fn mouse(button: i32) -> Self {
        Self {
            device: InputDevice::Mouse,
            key: button,
            action: BindAction::Toggle,
        }
    }

    /// A keyboard key that enables while held.
    pub const fn hold(key: i32) -> Self {
        Self::key(key).with_action(BindAction::Hold)
    }

    /// A keyboard key with [`BindAction::Smart`].
    pub const fn smart(key: i32) -> Self {
        Self::key(key).with_action(BindAction::Smart)
    }

    pub const fn with_action(mut self, action: BindAction) -> Self {
        self.action = action;
        self
    }

    pub const fn is_bound(&self) -> bool {
        self.key >= 0
    }

    /// Whether `input` is about this bind's key.
    pub fn matches(&self, input: &Input) -> bool {
        self.is_bound() && self.device == input.device && self.key == input.key
    }
}

impl Default for Bind {
    fn default() -> Self {
        Self::NONE
    }
}

/// Static description of a module, generated by [`#[module]`](macro@module).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModuleInfo {
    pub name: &'static str,
    pub category: Category,
    pub description: Option<&'static str>,
    pub aliases: &'static [&'static str],
    /// Enabled when registered.
    pub enabled: bool,
    pub hidden: bool,
    pub bind: Bind,
    /// Cannot be enabled; its settings are used by something else.
    pub not_activatable: bool,
    /// Disabled by [`ModuleManager::on_disconnect`].
    pub disable_on_quit: bool,
}

impl ModuleInfo {
    /// Whether `name` is the module's name or one of its aliases (ignoring ASCII case).
    pub fn is_named(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
            || self.aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
    }
}

/// Implemented by [`#[module]`](macro@module).
pub trait ModuleMeta {
    const INFO: ModuleInfo;

    /// The tag from `#[module(tag = "path")]`.
    fn default_tag(&self) -> Option<String> {
        None
    }
}

/// Lifecycle of a module; every method has a default, override what you need.
///
/// Hooks added through the `cx` of [`on_enabled`](Module::on_enabled) (or of any
/// handler) are removed when the module is disabled. A module's handlers only run while
/// it is enabled and [`should_run`](Module::should_run) returns `true`.
pub trait Module: ModuleMeta + Config + Default + Send + Sync + 'static {
    /// Called once, right after the module was registered.
    fn on_registered(&mut self, cx: &mut Ctx<'_, Self>) {
        let _ = cx;
    }

    fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
        let _ = cx;
    }

    /// Called while the module is still running, before its transient hooks are removed.
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        let _ = cx;
    }

    /// An extra condition for the handlers to run, like LiquidBounce's `inGame`. Asked for
    /// every event, see [`EventListener::running`](events::EventListener::running).
    fn should_run(&self, bus: &EventBus) -> bool {
        let _ = bus;
        true
    }

    /// Text shown next to the name in the array list; by default the value named by
    /// `#[module(tag = "...")]`.
    fn tag(&self) -> Option<String> {
        self.default_tag()
    }
}

/// Emitted after a module was enabled or disabled.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleToggled {
    pub name: &'static str,
    pub enabled: bool,
    /// Whether the module is hidden from the array list.
    pub hidden: bool,
}

/// A module of any type; what [`ModuleManager`] stores and GUIs work with.
pub trait DynModule: Any + Send + Sync {
    fn info(&self) -> &'static ModuleInfo;

    fn name(&self) -> &'static str {
        self.info().name
    }

    fn listener_id(&self) -> ListenerId;

    fn is_enabled(&self) -> bool;

    /// Whether its handlers run right now: enabled (or not activatable) and
    /// [`should_run`](Module::should_run). LiquidBounce's `running`.
    fn is_running(&self) -> bool;

    /// Enables or disables the module, calling its hooks. When called from one of the
    /// module's own handlers it is applied right after that handler returns.
    fn set_enabled(&self, enabled: bool);

    fn enable(&self) {
        self.set_enabled(true);
    }

    fn disable(&self) {
        self.set_enabled(false);
    }

    fn toggle(&self) {
        self.set_enabled(!self.is_enabled());
    }

    fn bind(&self) -> Bind;

    fn set_bind(&self, bind: Bind);

    fn is_hidden(&self) -> bool;

    fn set_hidden(&self, hidden: bool);

    /// `None` if the module has no tag, or is locked by one of its handlers right now.
    fn tag(&self) -> Option<String>;

    /// Shared access to the module's settings, for a GUI or an API, until the guard is
    /// dropped. `None` if this thread holds the module already (from one of its own
    /// handlers, or another guard).
    fn settings(&self) -> Option<ReadGuard<'_, dyn Group>>;

    /// Exclusive access to the module's settings until the guard is dropped. `None`
    /// like [`settings`](DynModule::settings).
    fn settings_mut(&self) -> Option<WriteGuard<'_, dyn Group>>;

    /// What the setting at a dotted `path` is at first, to reset it to that; see
    /// [`Config::default_value`]. `None` also like [`settings`](DynModule::settings).
    fn default_value(&self, path: &str) -> Option<NodeValue>;

    /// The schema of the module: a `toggle` node with `bind`, `hidden` and the settings.
    fn export(&self) -> Node;

    /// Applies the values of a node exported by [`export`](DynModule::export) (partial
    /// nodes are fine).
    fn import(&self, node: &Node) -> Result<(), Error>;

    /// Passes the module's state and settings, as one serializable value, to `f`
    /// (while the module is locked). Returns `false` if it is locked by one of its own
    /// handlers right now.
    fn with_serialize(&self, f: &mut dyn FnMut(&dyn erased_serde::Serialize)) -> bool;

    /// Updates state and settings in place from `{"enabled", "bind", "hidden",
    /// "settings": {...}}`; settings may also be given inline, next to `enabled`.
    fn deserialize_in_place(
        &self,
        deserializer: &mut dyn erased_serde::Deserializer<'_>,
    ) -> Result<(), erased_serde::Error>;

    fn into_any(self: Arc<Self>) -> Arc<dyn Any + Send + Sync>;
}

/// Reach the module a handler belongs to from its [`Ctx`].
pub trait ModuleCtx {
    /// The module this context belongs to (also inside nested configs of a module).
    fn current_module(&self) -> Option<Arc<dyn DynModule>>;

    /// [`current_module`](ModuleCtx::current_module) as a typed handle.
    fn module<M: Module>(&self) -> Option<ModuleHandle<M>> {
        ModuleHandle::from_dyn(self.current_module()?)
    }

    /// The manager of the current module, to reach other modules from a handler (like
    /// `ModuleScaffold.running` in LiquidBounce).
    fn modules(&self) -> Option<ModuleManager>;
}

impl<T: 'static> ModuleCtx for Ctx<'_, T> {
    fn current_module(&self) -> Option<Arc<dyn DynModule>> {
        let data = self.owner_data()?;
        data.downcast_ref::<manager::ModuleRef>()?.get()
    }

    fn modules(&self) -> Option<ModuleManager> {
        let data = self.owner_data()?;
        data.downcast_ref::<manager::ModuleRef>()?.manager()
    }
}
