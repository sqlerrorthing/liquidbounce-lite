use std::ops::{Deref, DerefMut};

use events::Subscriber;

use crate::{
    ErrorKind, Errors, Field, FieldMut, FieldRef, Group, Kind, NodeValue, Value, group, key_of,
};

/// A group that can be switched off; LiquidBounce's `ToggleableValueGroup`.
///
/// Event hooks inside only run while it is enabled. As a [`Group`], its first field is
/// `enabled`, followed by the fields of `T`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Toggleable<T> {
    pub enabled: bool,
    pub inner: T,
}

impl<T> Toggleable<T> {
    pub const fn new(enabled: bool, inner: T) -> Self {
        Self { enabled, inner }
    }

    pub const fn enabled(inner: T) -> Self {
        Self::new(true, inner)
    }

    pub const fn disabled(inner: T) -> Self {
        Self::new(false, inner)
    }
}

impl<T> Deref for Toggleable<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T> DerefMut for Toggleable<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}

static ENABLED: Field = Field::new("enabled", key_of("enabled"));

impl<T: Value> Group for Toggleable<T> {
    fn fields(&self) -> Vec<FieldRef<'_>> {
        let mut fields = vec![FieldRef::new(&ENABLED, &self.enabled)];
        if let Some(inner) = self.inner.as_group() {
            fields.extend(inner.fields());
        }
        fields
    }

    fn fields_mut(&mut self) -> Vec<FieldMut<'_>> {
        let mut fields = vec![FieldMut::new(&ENABLED, &mut self.enabled)];
        if let Some(inner) = self.inner.as_group_mut() {
            fields.extend(inner.fields_mut());
        }
        fields
    }
}

impl<T: Value> Value for Toggleable<T> {
    fn kind(&self) -> Kind {
        Kind::Toggle
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(self.enabled));
        self.inner.encode(out);
    }

    fn decode(&mut self, bytes: &[u8], field: &Field, errors: &mut Errors) {
        let Some((&enabled, rest)) = bytes.split_first() else {
            return errors.push(ErrorKind::UnexpectedEof);
        };
        match enabled {
            0 | 1 => self.enabled = enabled == 1,
            _ => errors.scope("enabled", |errors| errors.push(ErrorKind::OutOfRange)),
        }
        self.inner.decode(rest, field, errors);
    }

    fn export(&self, field: &Field) -> NodeValue {
        NodeValue::Toggle {
            enabled: self.enabled,
            fields: group::export_inner(&self.inner, field),
        }
    }

    fn import(&mut self, value: &NodeValue, _: &Field, errors: &mut Errors) {
        match value {
            NodeValue::Toggle { enabled, fields } => {
                self.enabled = *enabled;
                group::import_inner(&mut self.inner, fields, errors);
            }
            NodeValue::Bool { value } => self.enabled = *value,
            other => errors.mismatch(Kind::Toggle, other),
        }
    }

    fn as_group(&self) -> Option<&dyn Group> {
        Some(self)
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        Some(self)
    }

    fn is_active(&self) -> bool {
        self.enabled
    }

    fn subscribe_hooks(sub: &mut Subscriber<'_, Self>) {
        sub.child(|t| Some(&mut t.inner), T::is_active, T::subscribe_hooks);
    }
}
