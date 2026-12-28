use std::ops::{Deref, DerefMut};

use events::{Ctx, EventListener, Handle, ScopeId, Subscriber};
use serde::de::Deserializer;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Field, FieldMut, FieldRef, Group, Kind, NodeValue, Setting, Value, group};

/// A group that can be switched off; LiquidBounce's `ToggleableValueGroup`.
///
/// Its event hooks only run while it is enabled (and its parent runs). As a [`Group`],
/// its first field is `enabled`, followed by the fields of `T`; it serializes the same
/// way, as one struct.
///
/// Implement [`ToggleHooks`] for `T` to do something when the group is enabled or disabled.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Toggleable<T> {
    pub enabled: bool,
    pub inner: T,
    active: Active,
}

/// Set from [`ToggleHooks::on_enabled`] to [`ToggleHooks::on_disabled`], to the scope of the
/// hooks added in between. It is not part of the value: a clone starts without it.
#[derive(Debug, Default)]
struct Active(Option<ScopeId>);

impl Clone for Active {
    fn clone(&self) -> Self {
        Self(None)
    }
}

impl PartialEq for Active {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// What a group in a [`Toggleable`] does when it is enabled or disabled, like
/// `Module::on_enabled` and `Module::on_disabled` for a module; the `onEnabled` and
/// `onDisabled` of LiquidBounce's `ToggleableValueGroup`.
///
/// `#[derive(Config)]` finds the implementation on its own.
///
/// They follow both the group's own switch and those around it. Enabling a module calls
/// `on_enabled` of the module, then of the groups in it that are switched on, and disabling
/// it calls their `on_disabled` the same way. Switching a group of a disabled module calls
/// nothing. However `enabled` is changed, they are called once whatever changed it is done
/// with the listener: right after the handler, or when the guard is dropped.
///
/// Selecting another mode disables the groups in the old one if it is in
/// [`Modes`](crate::Modes). A bare mode enum drops the old mode without calling anything,
/// and so does replacing the whole [`Toggleable`].
///
/// ```
/// use configuration::events::{Ctx, EventBus};
/// use configuration::{Config, ToggleHooks, Toggleable};
///
/// #[derive(Config)]
/// struct Boost { #[config(skip)] ticks: u32 }
///
/// impl ToggleHooks for Boost {
///     fn on_enabled(&mut self, _: &mut Ctx<'_, Self>) { self.ticks = 20; }
///     fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) { self.ticks = 0; }
/// }
///
/// #[derive(Config)]
/// struct Fly { boost: Toggleable<Boost> }
///
/// let fly = EventBus::new().register(Fly::default());
/// fly.write().unwrap().boost.enabled = true;
/// assert_eq!(fly.read().unwrap().boost.ticks, 20);
/// ```
pub trait ToggleHooks: Sized {
    fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
        let _ = cx;
    }

    /// Called before the hooks that the group added through its [`Ctx`] are removed.
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        let _ = cx;
    }
}

#[doc(hidden)]
pub mod probe {
    //! Autoref specialization: calls [`ToggleHooks`] if a type has them.
    use std::marker::PhantomData;

    use events::Ctx;

    use super::ToggleHooks;

    #[derive(Debug)]
    pub struct ToggleProbe<T>(pub PhantomData<T>);

    pub trait ViaToggleHooks<T> {
        fn toggled(&self, value: &mut T, enabled: bool, cx: &mut Ctx<'_, T>);
    }

    impl<T: ToggleHooks> ViaToggleHooks<T> for ToggleProbe<T> {
        fn toggled(&self, value: &mut T, enabled: bool, cx: &mut Ctx<'_, T>) {
            if enabled {
                value.on_enabled(cx);
            } else {
                value.on_disabled(cx);
            }
        }
    }

    pub trait ViaNothing<T> {
        fn toggled(&self, _: &mut T, _: bool, _: &mut Ctx<'_, T>) {}
    }

    impl<T> ViaNothing<T> for &ToggleProbe<T> {}
}

impl<T> Toggleable<T> {
    pub const fn new(enabled: bool, inner: T) -> Self {
        Self {
            enabled,
            inner,
            active: Active(None),
        }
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
    fn running(&self) -> bool {
        self.enabled
    }

    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child_in_scope(
            |t| Some(&mut t.inner),
            T::running,
            |t| t.active.0,
            T::subscribe,
        );
    }

    fn update_state(&mut self, parent_enabled: bool, path: &dyn Fn() -> Handle<Self>) {
        let path = || path().child_in_scope(|t| Some(&mut t.inner), T::running, |t| t.active.0);
        let enabled = parent_enabled && self.enabled;
        match self.active.0 {
            None if enabled => {
                let scope = ScopeId::new();
                self.active.0 = Some(scope);
                self.inner.toggled(true, &mut path().ctx_in_scope(scope));
            }
            Some(scope) if !enabled => {
                self.active.0 = None;
                let handle = path();
                self.inner.toggled(false, &mut handle.ctx_in_scope(scope));
                handle.bus().remove_scope(scope);
            }
            _ => {}
        }
        self.inner.update_state(enabled, &path);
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
