//! Choices (unit-variant enums) and modes (enums whose variants wrap configs).

use std::fmt;

use serde::de::{EnumAccess, Error as _, VariantAccess, Visitor};
use serde::{Deserializer, Serializer};

use crate::group::{Ident, IdentSeed};
use crate::seed::InPlace;
use crate::{Field, NodeValue, Value, group};

/// One option of a [`Choice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    /// Display name (`#[config(name = "...")]`, the variant name by default).
    pub name: &'static str,
    /// Serde identifier: the variant name or `#[config(key = "...")]`.
    pub key: &'static str,
    /// Identifier in the binary format: `_N` for `#[config(id = N)]`, `key` otherwise.
    pub binary_key: &'static str,
}

impl Variant {
    pub const fn new(name: &'static str, key: &'static str) -> Self {
        Self {
            name,
            key,
            binary_key: key,
        }
    }

    pub const fn with_binary_key(mut self, binary_key: &'static str) -> Self {
        self.binary_key = binary_key;
        self
    }

    pub fn matches(&self, ident: &str) -> bool {
        ident == self.key || ident == self.binary_key || self.name.eq_ignore_ascii_case(ident)
    }
}

/// A value that is one of a fixed list of options: unit-variant enums (a choice) and
/// enums whose variants wrap configs (a mode group).
pub trait Choice {
    fn variants(&self) -> &'static [Variant];

    /// The binary keys of [`variants`](Choice::variants), for serde.
    fn variant_keys(&self) -> &'static [&'static str];

    /// Index of the selected option.
    fn selected(&self) -> usize;

    /// Selects an option by index. Switching modes resets the new mode to its default.
    /// Returns `false` if the index is out of bounds.
    fn select(&mut self, index: usize) -> bool;

    /// The config of the selected mode, if it has one.
    fn active(&self) -> Option<&dyn Value> {
        None
    }

    fn active_mut(&mut self) -> Option<&mut dyn Value> {
        None
    }

    fn selected_name(&self) -> &'static str {
        self.variants()[self.selected()].name
    }

    /// Display names of all options.
    fn names(&self) -> Vec<&'static str> {
        self.variants().iter().map(|v| v.name).collect()
    }

    /// Selects an option by display name or key (ignoring ASCII case).
    fn select_name(&mut self, name: &str) -> bool {
        match self.variants().iter().position(|v| v.matches(name)) {
            Some(index) => self.select(index),
            None => false,
        }
    }
}

impl fmt::Debug for dyn Choice + '_ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.selected_name())
    }
}

/// Serializes the selected option as an enum variant (a newtype variant for modes).
pub fn serialize<S: Serializer>(choice: &dyn Choice, serializer: S) -> Result<S::Ok, S::Error> {
    let index = choice.selected();
    let variant = &choice.variants()[index];
    let key = if serializer.is_human_readable() {
        variant.key
    } else {
        variant.binary_key
    };
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    match choice.active() {
        Some(inner) => serializer.serialize_newtype_variant(
            "Choice",
            index,
            key,
            inner as &dyn erased_serde::Serialize,
        ),
        None => serializer.serialize_unit_variant("Choice", index, key),
    }
}

/// Selects the variant named by the input and deserializes a mode's config in place
/// (switching modes starts from the new mode's defaults).
pub fn deserialize_in_place<'de, D: Deserializer<'de>>(
    choice: &mut dyn Choice,
    deserializer: D,
) -> Result<(), D::Error> {
    let keys = choice.variant_keys();
    deserializer.deserialize_enum("Choice", keys, ChoiceVisitor { choice })
}

struct ChoiceVisitor<'a> {
    choice: &'a mut dyn Choice,
}

impl<'de> Visitor<'de> for ChoiceVisitor<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "one of {:?}", self.choice.names())
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<(), A::Error> {
        let (ident, access) = data.variant_seed(IdentSeed)?;
        let variants = self.choice.variants();
        let index = match &ident {
            Ident::Name(name) => variants
                .iter()
                .position(|v| v.key == name || v.binary_key == name)
                .or_else(|| variants.iter().position(|v| v.matches(name))),
            Ident::Index(i) => usize::try_from(*i).ok().filter(|i| *i < variants.len()),
        };
        let Some(index) = index else {
            let name = match ident {
                Ident::Name(name) => name,
                Ident::Index(i) => i.to_string(),
            };
            return Err(A::Error::unknown_variant(&name, self.choice.variant_keys()));
        };
        self.choice.select(index);
        match self.choice.active_mut() {
            Some(inner) => access.newtype_variant_seed(InPlace {
                value: inner,
                field: &Field::ROOT,
            }),
            None => access.unit_variant(),
        }
    }
}

/// The schema of a choice (`mode = false`) or mode (`mode = true`).
pub fn export(choice: &dyn Choice, mode: bool) -> NodeValue {
    let value = choice.selected_name().to_owned();
    let choices = choice.names().into_iter().map(str::to_owned).collect();
    if mode {
        let fields = choice
            .active()
            .map(|inner| group::export_inner(inner, &Field::ROOT))
            .unwrap_or_default();
        NodeValue::Mode {
            value,
            choices,
            fields,
        }
    } else {
        NodeValue::Choice { value, choices }
    }
}
