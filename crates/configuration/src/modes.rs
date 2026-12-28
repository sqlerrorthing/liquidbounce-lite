//! Mode groups that remember the settings of every mode; LiquidBounce's
//! `ModeValueGroup`.

use std::fmt;
use std::ops::{Deref, DerefMut};

use events::{EventListener, Handle, Subscriber};
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::seed::InPlace;
use crate::{Choice, Field, Group, Kind, NodeValue, Setting, Value, Variant, choices};

/// A mode enum (`#[derive(Config)]` with variants wrapping configs) that keeps the
/// settings of the modes that are not selected, like LiquidBounce's `ModeValueGroup`:
/// switching from `Motion` to `Vanilla` and back restores `Motion`'s speed, and every
/// mode's settings are saved.
///
/// A bare mode enum only holds the selected mode, so switching resets the new mode to
/// its defaults; wrap it in `Modes` when that matters. Only the selected mode's
/// handlers run.
///
/// Serializes as a map: `{"selected": "Motion", "Vanilla": {...}, "Motion": {...}}`.
/// An input without `selected` that names one mode selects it (the shape of an exported
/// schema).
///
/// ```
/// use configuration::{Config, Modes};
///
/// #[derive(Config)]
/// struct Motion { #[config(default = 1.0)] speed: f32 }
///
/// #[derive(Config)]
/// struct Vanilla { glide: bool }
///
/// #[derive(Config)]
/// enum FlyMode { Vanilla(Vanilla), Motion(Motion) }
///
/// #[derive(Config)]
/// struct Fly { mode: Modes<FlyMode> }
///
/// let mut fly = Fly::default();
/// fly.mode.select_name("Motion");
/// fly.set("mode.speed", 3.0f32).unwrap();
/// fly.mode.select_name("Vanilla");
/// fly.mode.select_name("Motion");
/// assert!(matches!(*fly.mode, FlyMode::Motion(Motion { speed: 3.0 })));
/// ```
pub struct Modes<E> {
    active: E,
    /// The other modes by variant index, once they were selected or loaded.
    stash: Vec<Option<E>>,
}

impl<E: Choice + Default> Modes<E> {
    pub fn new(active: E) -> Self {
        Self {
            active,
            stash: Vec::new(),
        }
    }

    /// The selected mode.
    pub fn get(&self) -> &E {
        &self.active
    }

    pub fn get_mut(&mut self) -> &mut E {
        &mut self.active
    }

    /// The mode with this variant index, selected or not (created with its defaults if
    /// it was never used).
    pub fn mode_mut(&mut self, index: usize) -> Option<&mut E> {
        if index >= self.active.variants().len() {
            return None;
        }
        if index == self.active.selected() {
            return Some(&mut self.active);
        }
        Some(self.stashed(index))
    }

    fn stashed(&mut self, index: usize) -> &mut E {
        if self.stash.len() <= index {
            self.stash.resize_with(index + 1, || None);
        }
        self.stash[index].get_or_insert_with(|| {
            let mut mode = E::default();
            mode.select(index);
            mode
        })
    }

    /// Selects a mode by index, keeping the settings of the current one. Returns
    /// `false` if the index is out of bounds.
    pub fn select(&mut self, index: usize) -> bool {
        Choice::select(self, index)
    }

    /// Selects a mode by display name or key (ignoring ASCII case).
    pub fn select_name(&mut self, name: &str) -> bool {
        Choice::select_name(self, name)
    }

    /// Display name of the selected mode.
    pub fn selected_name(&self) -> &'static str {
        self.active.selected_name()
    }

    pub fn into_inner(self) -> E {
        self.active
    }
}

impl<E: Choice + Default> Default for Modes<E> {
    fn default() -> Self {
        Self::new(E::default())
    }
}

impl<E: Choice + Default> From<E> for Modes<E> {
    fn from(active: E) -> Self {
        Self::new(active)
    }
}

impl<E> Deref for Modes<E> {
    type Target = E;

    fn deref(&self) -> &E {
        &self.active
    }
}

impl<E> DerefMut for Modes<E> {
    fn deref_mut(&mut self) -> &mut E {
        &mut self.active
    }
}

impl<E: fmt::Debug> fmt::Debug for Modes<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Modes")
            .field("active", &self.active)
            .field("stash", &self.stash)
            .finish()
    }
}

/// Selecting keeps the settings of the mode that was selected before.
impl<E: Choice + Default> Choice for Modes<E> {
    fn variants(&self) -> &'static [Variant] {
        self.active.variants()
    }

    fn variant_keys(&self) -> &'static [&'static str] {
        self.active.variant_keys()
    }

    fn selected(&self) -> usize {
        self.active.selected()
    }

    fn select(&mut self, index: usize) -> bool {
        let current = self.active.selected();
        if index >= self.variants().len() {
            return false;
        }
        if index != current {
            self.stashed(index);
            let next = self.stash[index].take().expect("stashed above");
            let previous = std::mem::replace(&mut self.active, next);
            if self.stash.len() <= current {
                self.stash.resize_with(current + 1, || None);
            }
            self.stash[current] = Some(previous);
        }
        true
    }

    fn active(&self) -> Option<&dyn Value> {
        self.active.active()
    }

    fn active_mut(&mut self) -> Option<&mut dyn Value> {
        self.active.active_mut()
    }
}

impl<E> Setting for Modes<E> {
    type Options = ();
    const OPTIONS: () = ();
}

impl<E: Value> EventListener for Modes<E> {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child(|modes| Some(&mut modes.active), E::running, E::subscribe);
    }

    /// The groups in a mode that is not selected anymore get disabled.
    fn update_state(&mut self, parent_enabled: bool, path: &dyn Fn() -> Handle<Self>) {
        let path = || path().child(|modes| Some(&mut modes.active), E::running);
        for mode in self.stash.iter_mut().flatten() {
            mode.update_state(false, &path);
        }
        self.active.update_state(parent_enabled, &path);
    }
}

const SELECTED: &str = "selected";

impl<E: Choice + Default> Serialize for Modes<E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let human = serializer.is_human_readable();
        let key = |v: &Variant| if human { v.key } else { v.binary_key };
        let variants = self.variants();
        let modes: Vec<(usize, &dyn Value)> = std::iter::once(&self.active)
            .chain(self.stash.iter().flatten())
            .filter_map(|mode| Some((mode.selected(), mode.active()?)))
            .collect();
        let mut map = serializer.serialize_map(Some(1 + modes.len()))?;
        map.serialize_entry(SELECTED, key(&variants[self.selected()]))?;
        let mut modes = modes;
        modes.sort_by_key(|(index, _)| *index);
        for (index, settings) in modes {
            map.serialize_entry(
                key(&variants[index]),
                settings as &dyn erased_serde::Serialize,
            )?;
        }
        map.end()
    }
}

struct ModesVisitor<'a, E>(&'a mut Modes<E>);

impl<'de, E: Choice + Default> Visitor<'de> for ModesVisitor<'_, E> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the modes {:?}", self.0.names())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let variants = self.0.variants();
        let position = |name: &str| {
            variants
                .iter()
                .position(|v| v.key == name || v.binary_key == name)
                .or_else(|| variants.iter().position(|v| v.matches(name)))
        };
        let mut selected = false;
        let mut seen = Vec::new();
        while let Some(key) = map.next_key::<String>()? {
            if key == SELECTED {
                let name = map.next_value::<String>()?;
                match position(&name) {
                    Some(index) => {
                        self.0.select(index);
                        selected = true;
                    }
                    None => {
                        return Err(serde::de::Error::unknown_variant(
                            &name,
                            self.0.variant_keys(),
                        ));
                    }
                }
                continue;
            }
            let settings = position(&key)
                .and_then(|index| {
                    seen.push(index);
                    self.0.mode_mut(index)
                })
                .and_then(|mode| mode.active_mut());
            match settings {
                Some(value) => map.next_value_seed(InPlace {
                    value,
                    field: &Field::ROOT,
                })?,
                None => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        if !selected && let [index] = seen[..] {
            self.0.select(index);
        }
        Ok(())
    }
}

impl<E: Value + Choice + Default> Value for Modes<E> {
    fn kind(&self) -> Kind {
        Kind::Mode
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        serde::Deserializer::deserialize_map(deserializer, ModesVisitor(self))
    }

    fn export(&self, _: &Field) -> NodeValue {
        choices::export(self, true)
    }

    fn to_tag(&self) -> Option<String> {
        Some(self.selected_name().to_owned())
    }

    fn as_group(&self) -> Option<&dyn Group> {
        self.active.as_group()
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        self.active.as_group_mut()
    }

    fn as_choice(&self) -> Option<&dyn Choice> {
        Some(self)
    }

    fn as_choice_mut(&mut self) -> Option<&mut dyn Choice> {
        Some(self)
    }
}
