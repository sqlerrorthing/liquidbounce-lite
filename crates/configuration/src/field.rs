use std::any::Any;
use std::fmt;

use serde::Deserializer;

use crate::{Choice, Error, Group, Kind, Node, SetError, SetErrorReason, Value};

/// Static metadata of a value in a group. `#[derive(Config)]` generates one per field.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    /// Display name (`#[config(name = "...")]`, the field name by default).
    pub name: &'static str,
    /// Serde identifier: the field name or `#[config(key = "...")]`. Used in JSON.
    pub key: &'static str,
    /// Identifier in the binary format: `_N` for `#[config(id = N)]` (one byte with
    /// postbag), [`key`](Self::key) otherwise.
    pub binary_key: &'static str,
    pub description: Option<&'static str>,
    /// The [`Setting::Options`](crate::Setting::Options) of the value type.
    pub options: &'static (dyn Any + Send + Sync),
}

impl Field {
    /// Metadata of a top-level config, which is not a field of anything.
    pub const ROOT: Field = Field::new("", "", &());

    pub const fn new(
        name: &'static str,
        key: &'static str,
        options: &'static (dyn Any + Send + Sync),
    ) -> Self {
        Self {
            name,
            key,
            binary_key: key,
            description: None,
            options,
        }
    }

    pub const fn with_binary_key(mut self, binary_key: &'static str) -> Self {
        self.binary_key = binary_key;
        self
    }

    pub const fn with_description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    /// The options, if they are of type `O`.
    pub fn options<O: Any>(&self) -> Option<&'static O> {
        self.options.downcast_ref()
    }

    /// Whether a serialized identifier refers to this field: its key, binary key or
    /// display name (ignoring ASCII case).
    pub fn matches(&self, ident: &str) -> bool {
        ident == self.key || ident == self.binary_key || self.name.eq_ignore_ascii_case(ident)
    }

    pub(crate) fn serde_key(&self, human_readable: bool) -> &'static str {
        if human_readable {
            self.key
        } else {
            self.binary_key
        }
    }

    pub(crate) fn node(&self, value: &dyn Value) -> Node {
        Node::new(
            self.name,
            self.description.map(str::to_owned),
            value.export(self),
        )
    }
}

/// A value of a group together with its metadata.
#[derive(Clone, Copy)]
pub struct FieldRef<'a> {
    field: &'static Field,
    value: &'a dyn Value,
}

impl<'a> FieldRef<'a> {
    pub fn new(field: &'static Field, value: &'a dyn Value) -> Self {
        Self { field, value }
    }

    pub fn field(&self) -> &'static Field {
        self.field
    }

    pub fn name(&self) -> &'static str {
        self.field.name
    }

    pub fn kind(&self) -> Kind {
        self.value.kind()
    }

    pub fn value(&self) -> &'a dyn Value {
        self.value
    }

    /// Downcasts to the concrete type of the value.
    pub fn get<T: Value>(&self) -> Option<&'a T> {
        self.value.downcast_ref()
    }

    /// The options of the value, if they are of type `O`.
    pub fn options<O: Any>(&self) -> Option<&'static O> {
        self.field.options()
    }

    pub fn as_group(&self) -> Option<&'a dyn Group> {
        self.value.as_group()
    }

    pub fn as_choice(&self) -> Option<&'a dyn Choice> {
        self.value.as_choice()
    }

    pub fn export(&self) -> Node {
        self.field.node(self.value)
    }
}

impl fmt::Debug for FieldRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldRef")
            .field("name", &self.field.name)
            .field("value", &self.value.export(self.field))
            .finish()
    }
}

/// A mutable value of a group together with its metadata.
pub struct FieldMut<'a> {
    field: &'static Field,
    value: &'a mut dyn Value,
}

impl<'a> FieldMut<'a> {
    pub fn new(field: &'static Field, value: &'a mut dyn Value) -> Self {
        Self { field, value }
    }

    pub fn field(&self) -> &'static Field {
        self.field
    }

    pub fn name(&self) -> &'static str {
        self.field.name
    }

    pub fn kind(&self) -> Kind {
        self.value.kind()
    }

    pub fn value(&self) -> &dyn Value {
        self.value
    }

    pub fn value_mut(&mut self) -> &mut dyn Value {
        self.value
    }

    pub fn into_value(self) -> &'a mut dyn Value {
        self.value
    }

    /// The options of the value, if they are of type `O`.
    pub fn options<O: Any>(&self) -> Option<&'static O> {
        self.field.options()
    }

    /// Downcasts to the concrete type of the value.
    pub fn get<T: Value>(&self) -> Option<&T> {
        self.value.downcast_ref()
    }

    /// Downcasts mutably. Writes through this reference skip the options (ranges,
    /// length limits); prefer [`set`](Self::set) or [`update`](Self::update).
    pub fn downcast_mut<T: Value>(&mut self) -> Option<&mut T> {
        self.value.downcast_mut()
    }

    /// Replaces the value, then applies its options (clamps to the range, ...).
    /// Fails (giving `value` back) if `T` is not the type of this field.
    pub fn set<T: Value>(&mut self, value: T) -> Result<(), SetError<T>> {
        match self.value.downcast_mut::<T>() {
            Some(slot) => {
                *slot = value;
                slot.normalize(self.field);
                Ok(())
            }
            None => Err(SetError::new(value, SetErrorReason::WrongType)),
        }
    }

    /// Changes the value in place, then applies its options. Returns whether `T` is
    /// the type of this field.
    pub fn update<T: Value>(&mut self, f: impl FnOnce(&mut T)) -> bool {
        match self.value.downcast_mut::<T>() {
            Some(slot) => {
                f(slot);
                slot.normalize(self.field);
                true
            }
            None => false,
        }
    }

    /// Sets the value from any serde format (e.g. a JSON value sent by an API).
    pub fn deserialize<'de, D: Deserializer<'de>>(&mut self, deserializer: D) -> Result<(), Error> {
        crate::update_value(self.value, self.field, deserializer)
    }

    pub fn export(&self) -> Node {
        self.field.node(self.value)
    }

    pub fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        self.value.as_group_mut()
    }

    pub fn into_group(self) -> Option<&'a mut dyn Group> {
        self.value.as_group_mut()
    }

    pub fn as_choice_mut(&mut self) -> Option<&mut dyn Choice> {
        self.value.as_choice_mut()
    }

    pub fn into_choice(self) -> Option<&'a mut dyn Choice> {
        self.value.as_choice_mut()
    }
}

impl fmt::Debug for FieldMut<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FieldMut")
            .field("name", &self.field.name)
            .field("value", &self.value.export(self.field))
            .finish()
    }
}
