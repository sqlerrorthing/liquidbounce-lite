use std::fmt;

use crate::{Choice, ConfigErrors, Errors, Group, Kind, Node, NodeValue, Value};

/// Static metadata of one value in a group: name, storage key, description and,
/// for numbers, range/step/suffix. `#[derive(Config)]` generates one per field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub name: &'static str,
    pub key: u16,
    pub description: Option<&'static str>,
    pub range: Option<(f64, f64)>,
    pub step: Option<f64>,
    pub suffix: Option<&'static str>,
}

impl Field {
    /// Metadata for a top-level config, which is not a field of anything.
    pub const ROOT: Field = Field::new("", 0);

    pub const fn new(name: &'static str, key: u16) -> Self {
        Self {
            name,
            key,
            description: None,
            range: None,
            step: None,
            suffix: None,
        }
    }

    pub const fn with_description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub const fn with_range(mut self, min: f64, max: f64) -> Self {
        self.range = Some((min, max));
        self
    }

    pub const fn with_step(mut self, step: f64) -> Self {
        self.step = Some(step);
        self
    }

    pub const fn with_suffix(mut self, suffix: &'static str) -> Self {
        self.suffix = Some(suffix);
        self
    }

    pub(crate) fn node(&self, value: &dyn Value) -> Node {
        Node {
            name: self.name.to_owned(),
            description: self.description.map(str::to_owned),
            value: value.export(self),
        }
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

    /// Downcasts to the concrete type of the value.
    pub fn get<T: Value>(&self) -> Option<&T> {
        self.value.downcast_ref()
    }

    /// Downcasts mutably. Writes through this reference skip range checks; prefer
    /// [`set`](Self::set) or [`update`](Self::update).
    pub fn downcast_mut<T: Value>(&mut self) -> Option<&mut T> {
        self.value.downcast_mut()
    }

    /// Replaces the value (clamped to its range). Gives `value` back if `T` is not the
    /// type of this field.
    pub fn set<T: Value>(&mut self, value: T) -> Result<(), T> {
        match self.value.downcast_mut::<T>() {
            Some(slot) => {
                *slot = value;
                slot.normalize(self.field);
                Ok(())
            }
            None => Err(value),
        }
    }

    /// Changes the value in place (clamped to its range afterwards). Returns whether
    /// `T` is the type of this field.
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

    /// Applies a schema value (from an API) to this field.
    pub fn import(&mut self, value: &NodeValue) -> Result<(), ConfigErrors> {
        let mut errors = Errors::new();
        errors.scope(self.field.name, |errors| {
            self.value.import(value, self.field, errors)
        });
        errors.into_result()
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
