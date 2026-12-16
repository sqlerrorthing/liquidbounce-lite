//! Declarative configs, a Rust take on LiquidBounce's `Configurable` / `Value` system.
//!
//! * `#[derive(Config)]` on a struct with named fields makes a **group**; every field is
//!   a value (primitives, `String`, `Vec<T>`, nested configs, choice/mode enums,
//!   [`Toggleable<T>`]). Field settings go in `#[config(...)]`, descriptions come from
//!   `///` comments.
//! * `#[derive(Config)]` on an enum makes a **choice** (unit variants, LiquidBounce's
//!   `enumChoice`) or a **mode group** (variants wrapping a config struct,
//!   LiquidBounce's `choices`/`ModeValueGroup`).
//! * Every config is an [`EventListener`](events::EventListener): declare handlers with
//!   `#[config(listen(Event, ...))]` (for [`Handler<E>`](events::Handler) impls) or
//!   `#[config(subscribe = path)]`. Nested configs are subscribed with their parent;
//!   handlers inside a mode only run while that mode is selected, handlers inside a
//!   [`Toggleable`] only while it is enabled.
//! * GUIs walk the tree through [`Group::fields_mut`], downcast with
//!   [`FieldMut::get`]/[`FieldMut::downcast_mut`] and write with [`FieldMut::set`]
//!   (ranges are enforced).
//! * [`Config::export_schema`] produces a serde-serializable [`Node`] tree with values
//!   and metadata (types, ranges, choices, descriptions) for an API;
//!   [`Config::import_schema`] applies such a tree (partial trees are fine).
//! * [`Config::to_bytes`]/[`Config::load_bytes`] persist values in a compact binary
//!   format: no names, types or ranges are stored, only a 2-byte key per field, so
//!   renamed display names, reordered fields, added and removed fields all keep
//!   loading. See [`codec`].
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
//! let bytes = fly.to_bytes();
//! let mut loaded = Fly::default();
//! loaded.load_bytes(&bytes).unwrap();
//! assert!(matches!(loaded.mode, FlyMode::Motion(Motion { speed: 3.0 })));
//!
//! // API side.
//! let json = serde_json::to_string(&fly.export_schema("Fly")).unwrap();
//! let node = serde_json::from_str(&json).unwrap();
//! Fly::default().import_schema(&node).unwrap();
//! ```

extern crate self as configuration;

mod choice_impl;
pub mod codec;
mod error;
mod field;
pub mod group;
mod schema;
mod toggleable;
mod value;

pub use choice_impl::Choice;
pub use error::{ConfigError, ConfigErrors, ErrorKind, Errors};
pub use field::{Field, FieldMut, FieldRef};
pub use group::{Group, find, find_mut, visit, visit_mut};
pub use schema::{Node, NodeValue};
pub use toggleable::Toggleable;
pub use value::{Kind, Value};

/// Helpers used by the code `#[derive(Config)]` generates for enums.
pub mod choice {
    pub use crate::choice_impl::{find, names};
}

/// `#[derive(Config)]`, see the [crate docs](crate).
///
/// Container attributes (`#[config(...)]` on the struct):
/// * `listen(EventA, EventB)`: subscribe the struct's `Handler<EventA>`... impls
/// * `subscribe = path`: call `path(&mut Subscriber<Self>)` to add closure hooks
/// * `running = path`: `fn(&Self) -> bool`, whether the struct's hooks run
/// * `no_default`: don't generate `Default` (implement it yourself)
/// * `crate = path`: path to this crate if it is renamed
///
/// Field attributes:
/// * `name = "Display Name"` (defaults to the field name)
/// * `key = "old_name"`: storage key, defaults to the field name; keep the old name
///   here when renaming a field to keep loading old configs
/// * `description = "..."` (defaults to the doc comment)
/// * `range = min..=max`, `step = x`, `suffix = "blocks"` for numbers
/// * `default = expr` (defaults to `Default::default()`)
/// * `skip`: not a value (not persisted or shown)
/// * `listener`: not a value, but an `EventListener` child (e.g. [`ComputedOn`](events::ComputedOn))
///
/// Variant attributes: `name`, `key`, `default` (the default variant; the first otherwise).
pub use macros::Config;

pub use events;

#[doc(hidden)]
pub mod __private {
    pub use events;
}

/// The 2-byte storage key of a field or variant name.
///
/// `#[derive(Config)]` computes the same value at compile time (and rejects collisions).
pub const fn key_of(name: &str) -> u16 {
    let bytes = name.as_bytes();
    let mut hash: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u32;
        hash = hash.wrapping_mul(0x0100_0193);
        i += 1;
    }
    ((hash >> 16) ^ (hash & 0xffff)) as u16
}

/// Whole-config operations, implemented for every [`Group`] value (every
/// `#[derive(Config)]` struct).
pub trait Config: Value + Group {
    /// Serializes all values: a 5-byte header, then the [`codec`] payload.
    fn to_bytes(&self) -> Vec<u8> {
        codec::to_bytes(self)
    }

    /// Loads values written by [`to_bytes`](Config::to_bytes) on top of the current ones.
    ///
    /// Unknown fields are ignored and fields missing from `bytes` keep their value.
    /// Fields that fail to decode keep their value too and are reported in the error;
    /// everything else is still loaded.
    fn load_bytes(&mut self, bytes: &[u8]) -> Result<(), ConfigErrors> {
        codec::load_bytes(self, bytes)
    }

    /// The schema of this config with its current values, for an API or a GUI.
    fn export_schema(&self, name: &str) -> Node {
        Node {
            name: name.to_owned(),
            description: None,
            value: self.export(&Field::ROOT),
        }
    }

    /// Applies values from a schema tree (only `value`/`enabled`/`fields` are read;
    /// fields missing from the tree are left alone).
    fn import_schema(&mut self, node: &Node) -> Result<(), ConfigErrors> {
        let mut errors = Errors::new();
        self.import(&node.value, &Field::ROOT, &mut errors);
        errors.into_result()
    }
}

impl<T: Value + Group> Config for T {}
