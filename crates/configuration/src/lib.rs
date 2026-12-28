//! Declarative configs, a Rust take on LiquidBounce's `Configurable` / `Value` system.
//!
//! * `#[derive(Config)]` on a struct with named fields makes a **group**; every field is
//!   a value: `bool`, numbers (sliders with a `range`), `RangeInclusive` of numbers
//!   (`intRange`/`floatRange`), `String`, [`Color`], [`Curve`],
//!   `Option<Key>` (a [`Key`] or none), `Vec<T>`, nested configs,
//!   choice/mode enums, [`MultiChoice<E>`] (`multiEnumChoice`), [`Modes<E>`] (a mode
//!   group that keeps every mode's settings), [`Toggleable<T>`], or a type of your own
//!   (implement [`Value`] and [`Setting`]; export it as [`NodeValue::Custom`]). Field settings go in `#[config(...)]`, descriptions come from
//!   `///` comments.
//! * `#[derive(Config)]` on an enum makes a **choice** (unit variants, LiquidBounce's
//!   `enumChoice`) or a **mode group** (variants wrapping a config struct,
//!   LiquidBounce's `choices`/`ModeValueGroup`).
//! * Every value is an [`EventListener`](events::EventListener) and every field is a
//!   child of its group, so a value's handlers only run while its parent runs. Declare
//!   handlers as `#[on]` methods of a [`#[handlers]`](macro@handlers) impl block
//!   (subscribed automatically), with `#[config(listen(Event, ...))]` (for
//!   [`Handler<E>`](events::Handler) impls) or `#[config(subscribe = path)]`. Handlers inside a mode only run while that
//!   mode is selected, handlers inside a [`Toggleable`] only while it is enabled.
//! * GUIs walk the tree through [`Group::fields_mut`], downcast with
//!   [`FieldMut::get`]/[`FieldMut::downcast_mut`] and write with [`FieldMut::set`]
//!   (ranges are enforced), or by path with [`Config::get`]/[`Config::set`], which also
//!   run the `on_changed` hooks of the groups on the way.
//! * Per-type settings (a slider's `range`, a text's `max_chars`, ...) are defined by the
//!   value type through [`Setting`]; see [`options`].
//! * Configs implement serde's `Serialize`/`Deserialize`, and every value deserializes
//!   *in place*: [`Config::update`] applies any serde input (e.g. a partial JSON
//!   document from an API) on top of the current values, with the failing path
//!   reported through [`serde_path_to_error`].
//! * [`Config::to_bytes`]/[`Config::load_bytes`] persist with
//!   [postbag](https://docs.rs/postbag), a compact binary format with forward and
//!   backward compatibility (fields can be added, removed and reordered). See [`binary`].
//! * [`Config::export_schema`] produces a serde-serializable [`Node`] tree with values
//!   and metadata (types, ranges, choices, descriptions) for an API;
//!   [`Config::import_schema`] applies such a tree.
//!
//! ```
//! use configuration::{Choice, Config, Group, Toggleable};
//!
//! #[derive(Config, Debug, PartialEq)]
//! enum Rotations { Legit, #[config(default)] Blatant }
//!
//! #[derive(Config)]
//! struct Motion {
//!     /// Horizontal speed.
//!     #[config(range = 0.1..=10.0, step = 0.1, default = 1.5)]
//!     speed: f32,
//! }
//!
//! #[derive(Config)]
//! struct Vanilla { glide: bool }
//!
//! #[derive(Config)]
//! enum FlyMode { Vanilla(Vanilla), Motion(Motion) }
//!
//! #[derive(Config)]
//! struct Fly {
//!     mode: FlyMode,
//!     rotations: Rotations,
//!     #[config(range = 1..=20, default = 4)]
//!     ticks: u32,
//!     anti_kick: Toggleable<Vanilla>,
//! }
//!
//! let mut fly = Fly::default();
//!
//! // GUI side: iterate, downcast, set.
//! for mut field in fly.fields_mut() {
//!     if let Some(ticks) = field.get::<u32>() {
//!         assert_eq!(*ticks, 4);
//!         field.set(100u32).unwrap(); // clamped to the range
//!     }
//! }
//! assert_eq!(fly.ticks, 20);
//! configuration::find_mut(&mut fly, "mode").unwrap().as_choice_mut().unwrap().select(1);
//! configuration::find_mut(&mut fly, "mode.speed").unwrap().set(3.0f32).unwrap();
//!
//! // Persistence.
//! let bytes = fly.to_bytes().unwrap();
//! let mut loaded = Fly::default();
//! loaded.load_bytes(&bytes).unwrap();
//! assert!(matches!(loaded.mode, FlyMode::Motion(Motion { speed: 3.0 })));
//!
//! // API side: schema out, partial values in.
//! let schema = serde_json::to_string(&fly.export_schema("Fly")).unwrap();
//! loaded.update(serde_json::json!({ "ticks": 7, "mode": { "Motion": { "speed": 2.0 } } })).unwrap();
//! assert_eq!(loaded.ticks, 7);
//! let error = loaded.update(serde_json::json!({ "mode": { "Motion": { "speed": "fast" } } })).unwrap_err();
//! assert_eq!(error.path, "mode.Motion.speed");
//! ```

extern crate self as configuration;

pub mod binary;
mod choice;
mod color;
mod curve;
mod error;
mod field;
pub mod group;
mod key;
pub mod keys;
mod modes;
mod multi;
pub mod options;
mod schema;
mod seed;
mod toggleable;
mod value;

pub use choice::{Choice, Variant};
pub use color::{Color, ParseColorError};
pub use curve::{Axis, Curve, CurveOptions};
pub use error::{Error, SetError, SetErrorReason};
pub use field::{Field, FieldMut, FieldRef};
pub use group::{Group, Identifier, change, find, find_mut, visit, visit_mut};
pub use key::{InputDevice, Key, ParseKeyError};
pub use modes::Modes;
pub use multi::{MultiChoice, MultiChoiceOptions, OrderedChoice};
pub use options::{NumberOptions, Setting, TextOptions};
pub use schema::{AxisNode, Node, NodeValue, Values};
pub use seed::InPlace;
pub use toggleable::{ToggleHooks, Toggleable};
pub use value::{Kind, Value};

/// Helpers used by the code `#[derive(Config)]` generates for enums.
pub mod choices {
    pub use crate::choice::{deserialize_in_place, export, serialize};
}

/// `#[derive(Config)]`, see the [crate docs](crate).
///
/// Container attributes (`#[config(...)]` on the type):
/// * `listen(EventA, EventB)`: subscribe the struct's `Handler<EventA>`... impls
/// * `subscribe = path`: call `path(&mut Subscriber<Self>)` to add closure hooks
/// * `running = path`: `fn(&Self) -> bool`, an extra condition for the struct's
///   hooks (see [`EventListener::running`](events::EventListener::running))
/// * `on_changed = path`: `fn(&mut Self, &'static Field)`, called after any field
///   changed (see [`Group::changed`])
/// * `no_default`: don't generate `Default` (implement it yourself)
/// * `crate = path`: path to this crate if it is renamed
///
/// Field attributes:
/// * `name = "Display Name"` (defaults to the field name)
/// * `key = "old_name"`: serde identifier, defaults to the field name; keep the old
///   name here when renaming a field to keep loading old configs
/// * `id = N` (0..=59): store the identifier as one byte in the binary format
/// * `description = "..."` (defaults to the doc comment)
/// * `default = expr` (defaults to `Default::default()`)
/// * `skip`: not a value (not persisted, shown or subscribed)
/// * `listener`: not a value, but subscribed as a child listener (e.g. a
///   [`ComputedOn`](events::ComputedOn))
/// * `flatten`: the fields of this group appear as if they were fields of the struct, to
///   add settings to a shared group. No two may have the same name.
/// * `on_changed = path`: `fn(&mut Self)`, called after this field changed through
///   [`Config::set`], [`change`], loading or an update (LiquidBounce's `onChanged`;
///   fix up dependent values here)
/// * `visible = path`: `fn(&Self) -> bool`, whether a GUI shows the field right now
///   (LiquidBounce's `visibleWhen`; exported as [`Node::visible`])
/// * anything else sets the value type's [options]: `range = 0.0..=1.0`,
///   `step = 0.1`, `suffix = "ms"`, `max_chars = 16`, `multiline`, ...
///
/// Variant attributes: `name`, `key`, `id`, `default` (the default variant; the first
/// otherwise).
pub use macros::Config;

pub use events;

/// [`events::handlers`] with this crate's path to `events`: `#[on]` methods of a config
/// become its hooks, subscribed by `#[derive(Config)]` without further setup.
pub use macros::config_handlers as handlers;

#[doc(hidden)]
pub mod __private {
    pub use erased_serde;
    pub use events;
    pub use serde;

    pub use crate::toggleable::probe::{ToggleProbe, ViaNothing, ViaToggleHooks};
}

/// Runs `deserialize` on `deserializer` wrapped with [`serde_path_to_error`], so a
/// failure reports the path of the value that failed.
pub fn track_path<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    deserialize: impl FnOnce(
        &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error>,
) -> Result<(), Error> {
    let mut track = serde_path_to_error::Track::new();
    let result = {
        let tracked = serde_path_to_error::Deserializer::new(deserializer, &mut track);
        let mut erased = <dyn erased_serde::Deserializer>::erase(tracked);
        deserialize(&mut erased)
    };
    result.map_err(|e| Error::new(track.path(), e))
}

/// Deserializes into a value in place, tracking the path of a failure.
pub fn update_value<'de, D: serde::Deserializer<'de>>(
    value: &mut dyn Value,
    field: &Field,
    deserializer: D,
) -> Result<(), Error> {
    track_path(deserializer, |de| value.deserialize_in_place(field, de))
}

/// Whole-config operations, implemented for every [`Group`] value (every
/// `#[derive(Config)]` struct).
pub trait Config: Value + Group + Sized {
    /// Serializes all values with [postbag](binary).
    fn to_bytes(&self) -> Result<Vec<u8>, Error> {
        binary::to_bytes(self as &dyn erased_serde::Serialize)
    }

    /// Loads values written by [`to_bytes`](Config::to_bytes) on top of the current ones.
    /// Fields missing from `bytes` keep their value, unknown ones are skipped.
    fn load_bytes(&mut self, bytes: &[u8]) -> Result<(), Error>
    where
        Self: Default,
    {
        let (value, result) =
            binary::load_with(bytes, std::mem::take(self), |config: &mut Self, de| {
                config.deserialize_in_place(&Field::ROOT, de)
            });
        *self = value;
        result
    }

    /// Applies values from any serde input on top of the current ones (a partial JSON
    /// document from an API, a TOML file, ...).
    fn update<'de, D: serde::Deserializer<'de>>(&mut self, deserializer: D) -> Result<(), Error> {
        update_value(self, &Field::ROOT, deserializer)
    }

    /// The schema of this config with its current values, for an API or a GUI.
    fn export_schema(&self, name: &str) -> Node {
        Node::new(name, None, self.export(&Field::ROOT))
    }

    /// The value at a dotted `path` (`"mode.speed"`), downcast to `T`.
    fn get<T: Value>(&self, path: &str) -> Option<&T> {
        (self as &dyn Group).get(path)
    }

    /// Sets the value at a dotted `path`, applies its options and runs the
    /// [`on_changed`](Group::changed) hooks on the way. The error gives `value` back.
    fn set<T: Value>(&mut self, path: &str, value: T) -> Result<(), SetError<T>> {
        (self as &mut dyn Group).set(path, value)
    }

    /// What the value at a dotted `path` is at first, before anything changes it;
    /// LiquidBounce's `Value.defaultValue`. In a mode, that is a value of the selected one.
    fn default_value(&self, path: &str) -> Option<NodeValue>
    where
        Self: Default,
    {
        let mut defaults = Self::default();
        let default = group::find_default(&mut defaults, self, path)?;
        Some(default.export().value)
    }

    /// Applies the values of a schema tree (see [`Node::values`]).
    fn import_schema(&mut self, node: &Node) -> Result<(), Error> {
        let values = serde_json::to_value(node.values()).map_err(|e| Error::new("", e))?;
        self.update(values)
    }
}

impl<T: Value + Group> Config for T {}
