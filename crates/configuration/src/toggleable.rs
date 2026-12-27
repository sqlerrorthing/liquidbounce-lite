use std::ops::{Deref, DerefMut};

use events::{EventBus, EventListener, Subscriber};
use serde::de::Deserializer;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Field, FieldMut, FieldRef, Group, Kind, NodeValue, Setting, Value, group};

/// A group that can be switched off; LiquidBounce's `ToggleableValueGroup`.
///
/// Its event hooks only run while it is enabled (and its parent runs). As a [`Group`],
/// its first field is `enabled`, followed by the fields of `T`; it serializes the same
/// way, as one struct.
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

static ENABLED: Field = Field::new("enabled", "enabled", &());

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

    fn changed(&mut self, field: &'static Field) {
        if !std::ptr::eq(field, &ENABLED)
            && let Some(inner) = self.inner.as_group_mut()
        {
            inner.changed(field);
        }
    }

    fn is_visible(&self, field: &'static Field) -> bool {
        match self.inner.as_group() {
            Some(inner) if !std::ptr::eq(field, &ENABLED) => inner.is_visible(field),
            _ => true,
        }
    }
}

impl<T> Setting for Toggleable<T> {
    type Options = ();
    const OPTIONS: () = ();
}

impl<T: Value> Serialize for Toggleable<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        group::serialize(self, serializer)
    }
}

impl<'de, T: Value + Default> Deserialize<'de> for Toggleable<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut value = Self::default();
        group::deserialize_in_place(&mut value, &[], deserializer)?;
        Ok(value)
    }
}

impl<T: Value> EventListener for Toggleable<T> {
    fn running(&self, _: &EventBus) -> bool {
        self.enabled
    }

    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child(|t| Some(&mut t.inner), T::running, T::subscribe);
    }
}

impl<T: Value> Value for Toggleable<T> {
    fn kind(&self) -> Kind {
        Kind::Toggle
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        group::deserialize_in_place(self, &[], deserializer)
    }

    fn export(&self, field: &Field) -> NodeValue {
        NodeValue::Toggle {
            enabled: self.enabled,
            fields: group::export_inner(&self.inner, field),
        }
    }

    fn as_group(&self) -> Option<&dyn Group> {
        Some(self)
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        Some(self)
    }
}
