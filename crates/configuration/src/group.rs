//! Groups of named values, and the helpers `#[derive(Config)]` builds them from.

use std::fmt;

use serde::de::{IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeStruct;
use serde::{Deserializer, Serializer};

use crate::seed::InPlace;
use crate::{Field, FieldMut, FieldRef, Node, NodeValue, Value};

/// A set of named values; LiquidBounce's `ValueGroup`.
///
/// Iterate it to build a GUI: every [`FieldMut`] can be downcast to its concrete type,
/// set, or opened as a nested group / choice.
pub trait Group {
    fn fields(&self) -> Vec<FieldRef<'_>>;

    fn fields_mut(&mut self) -> Vec<FieldMut<'_>>;

    fn field(&self, name: &str) -> Option<FieldRef<'_>> {
        self.fields().into_iter().find(|f| f.field().matches(name))
    }

    fn field_mut(&mut self, name: &str) -> Option<FieldMut<'_>> {
        self.fields_mut()
            .into_iter()
            .find(|f| f.field().matches(name))
    }
}

impl fmt::Debug for dyn Group + '_ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.fields()).finish()
    }
}

fn split(path: &str) -> (&str, Option<&str>) {
    match path.split_once('.') {
        Some((head, rest)) => (head, Some(rest)),
        None => (path, None),
    }
}

/// Looks a value up by a dotted path of field names, e.g. `"mode.speed"`. A mode's
/// fields are reached through the mode itself (`mode.speed` is `speed` of the active mode).
pub fn find<'a>(group: &'a dyn Group, path: &str) -> Option<FieldRef<'a>> {
    let (head, rest) = split(path);
    let field = group
        .fields()
        .into_iter()
        .find(|f| f.field().matches(head))?;
    match rest {
        None => Some(field),
        Some(rest) => find(field.as_group()?, rest),
    }
}

/// Mutable [`find`].
pub fn find_mut<'a>(group: &'a mut dyn Group, path: &str) -> Option<FieldMut<'a>> {
    let (head, rest) = split(path);
    let field = group
        .fields_mut()
        .into_iter()
        .find(|f| f.field().matches(head))?;
    match rest {
        None => Some(field),
        Some(rest) => find_mut(field.into_group()?, rest),
    }
}

/// Calls `f` for every value in the tree (depth first, parents before children) with
/// its dotted path; LiquidBounce's `collectValuesRecursively`.
pub fn visit(group: &dyn Group, f: &mut dyn FnMut(&str, FieldRef<'_>)) {
    fn walk(group: &dyn Group, prefix: &str, f: &mut dyn FnMut(&str, FieldRef<'_>)) {
        for field in group.fields() {
            let path = join(prefix, field.name());
            f(&path, field);
            if let Some(inner) = field.as_group() {
                walk(inner, &path, f);
            }
        }
    }
    walk(group, "", f);
}

/// Mutable [`visit`].
pub fn visit_mut(group: &mut dyn Group, f: &mut dyn FnMut(&str, &mut FieldMut<'_>)) {
    fn walk(group: &mut dyn Group, prefix: &str, f: &mut dyn FnMut(&str, &mut FieldMut<'_>)) {
        for mut field in group.fields_mut() {
            let path = join(prefix, field.name());
            f(&path, &mut field);
            if let Some(inner) = field.into_group() {
                walk(inner, &path, f);
            }
        }
    }
    walk(group, "", f);
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}

/// Serializes a group as a struct. Human-readable formats get the field keys, binary
/// ones the binary keys (`_N` for `#[config(id = N)]`).
pub fn serialize<S: Serializer>(group: &dyn Group, serializer: S) -> Result<S::Ok, S::Error> {
    let human = serializer.is_human_readable();
    let fields = group.fields();
    let mut state = serializer.serialize_struct("Config", fields.len())?;
    for field in &fields {
        state.serialize_field(
            field.field().serde_key(human),
            field.value() as &dyn erased_serde::Serialize,
        )?;
    }
    state.end()
}

/// Deserializes a struct into the fields of a group, in place: fields missing from the
/// input keep their value, unknown fields are skipped.
pub fn deserialize_in_place<'de, D: Deserializer<'de>>(
    group: &mut dyn Group,
    keys: &'static [&'static str],
    deserializer: D,
) -> Result<(), D::Error> {
    deserializer.deserialize_struct("Config", keys, GroupVisitor { group })
}

struct GroupVisitor<'a> {
    group: &'a mut dyn Group,
}

/// A struct field or enum variant identifier, for hand-written `Deserialize` impls
/// that work with both JSON and postbag (index-based formats yield the index as text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identifier(pub String);

impl<'de> serde::Deserialize<'de> for Identifier {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Identifier(match IdentSeed.deserialize(deserializer)? {
            Ident::Name(name) => name,
            Ident::Index(index) => index.to_string(),
        }))
    }
}

use serde::de::DeserializeSeed as _;

/// A struct field identifier: a name, or an index from formats without names.
pub(crate) enum Ident {
    Name(String),
    Index(u64),
}

pub(crate) struct IdentSeed;

impl<'de> serde::de::DeserializeSeed<'de> for IdentSeed {
    type Value = Ident;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Ident, D::Error> {
        deserializer.deserialize_identifier(self)
    }
}

impl Visitor<'_> for IdentSeed {
    type Value = Ident;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an identifier")
    }

    fn visit_str<E>(self, v: &str) -> Result<Ident, E> {
        Ok(Ident::Name(v.to_owned()))
    }

    fn visit_string<E>(self, v: String) -> Result<Ident, E> {
        Ok(Ident::Name(v))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Ident, E> {
        Ok(Ident::Index(v))
    }
}

impl<'de> Visitor<'de> for GroupVisitor<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a config group")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut fields = self.group.fields_mut();
        while let Some(ident) = map.next_key_seed(IdentSeed)? {
            let index = match &ident {
                Ident::Name(name) => fields
                    .iter()
                    .position(|f| f.field().key == name || f.field().binary_key == name)
                    .or_else(|| fields.iter().position(|f| f.field().matches(name))),
                Ident::Index(i) => usize::try_from(*i).ok().filter(|i| *i < fields.len()),
            };
            match index {
                Some(index) => {
                    let field = &mut fields[index];
                    let meta = field.field();
                    map.next_value_seed(InPlace {
                        value: field.value_mut(),
                        field: meta,
                    })?;
                }
                None => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        for mut field in self.group.fields_mut() {
            let meta = field.field();
            if seq
                .next_element_seed(InPlace {
                    value: field.value_mut(),
                    field: meta,
                })?
                .is_none()
            {
                break;
            }
        }
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(())
    }
}

pub fn export(group: &dyn Group) -> Vec<Node> {
    group.fields().iter().map(FieldRef::export).collect()
}

/// The fields of a value if it is a group, nothing otherwise.
pub fn export_inner(value: &dyn Value, field: &Field) -> Vec<Node> {
    match value.export(field) {
        NodeValue::Group { fields } => fields,
        _ => Vec::new(),
    }
}
