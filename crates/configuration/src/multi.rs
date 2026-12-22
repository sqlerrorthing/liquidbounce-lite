//! Sets of choice options; LiquidBounce's `multiEnumChoice`.

use std::fmt;
use std::marker::PhantomData;

use events::EventListener;
use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};

use crate::{Choice, Field, Kind, NodeValue, Setting, Value, Variant};

/// Options of a [`MultiChoice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MultiChoiceOptions {
    /// At least one option stays selected (the enum's default when it would be empty);
    /// the opposite of LiquidBounce's `canBeNone`.
    pub not_empty: bool,
}

/// Any number of the options of a unit-variant `#[derive(Config)]` enum, shown as a list
/// of checkboxes; LiquidBounce's `multiEnumChoice`.
///
/// ```
/// use configuration::{Config, MultiChoice};
///
/// #[derive(Config, Debug, PartialEq)]
/// enum Target { Players, Mobs, Animals }
///
/// #[derive(Config)]
/// struct Aura {
///     #[config(not_empty, default = [Target::Players].into_iter().collect())]
///     targets: MultiChoice<Target>,
/// }
///
/// let mut aura = Aura::default();
/// aura.targets.insert(Target::Mobs);
/// assert!(aura.targets.contains(&Target::Mobs));
/// assert_eq!(serde_json::to_string(&aura.targets).unwrap(), r#"["Players","Mobs"]"#);
/// ```
///
/// # Panics
/// Holds up to 64 options; inserting an option past that panics.
pub struct MultiChoice<E> {
    bits: u64,
    _choice: PhantomData<fn() -> E>,
}

impl<E> Clone for MultiChoice<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Copy for MultiChoice<E> {}

impl<E> PartialEq for MultiChoice<E> {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits
    }
}

impl<E> Eq for MultiChoice<E> {}

impl<E> Default for MultiChoice<E> {
    fn default() -> Self {
        Self {
            bits: 0,
            _choice: PhantomData,
        }
    }
}

fn bit(index: usize) -> u64 {
    u32::try_from(index)
        .ok()
        .and_then(|i| 1u64.checked_shl(i))
        .expect("a MultiChoice holds up to 64 options")
}

impl<E: Choice + Default> MultiChoice<E> {
    /// Nothing selected.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every option of `E`.
    pub fn variants() -> &'static [Variant] {
        E::default().variants()
    }

    pub fn contains(&self, option: &E) -> bool {
        self.contains_index(option.selected())
    }

    pub fn contains_index(&self, index: usize) -> bool {
        index < 64 && self.bits & bit(index) != 0
    }

    /// Returns whether it was not selected before.
    pub fn insert(&mut self, option: E) -> bool {
        self.set_index(option.selected(), true)
    }

    /// Returns whether it was selected.
    pub fn remove(&mut self, option: &E) -> bool {
        self.set_index(option.selected(), false)
    }

    /// Selects or deselects an option by index (for a GUI). Returns whether that
    /// changed anything.
    pub fn set_index(&mut self, index: usize, selected: bool) -> bool {
        let was = self.contains_index(index);
        if selected {
            self.bits |= bit(index);
        } else if index < 64 {
            self.bits &= !bit(index);
        }
        was != selected
    }

    pub fn clear(&mut self) {
        self.bits = 0;
    }

    pub fn len(&self) -> usize {
        self.bits.count_ones() as usize
    }

    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// Indices of the selected options.
    pub fn indices(&self) -> impl Iterator<Item = usize> + use<E> {
        let bits = self.bits;
        (0..64).filter(move |i| bits & (1 << i) != 0)
    }

    /// The selected options, in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = E> + use<E> {
        self.indices().map(|index| {
            let mut option = E::default();
            option.select(index);
            option
        })
    }

    /// Display names of the selected options.
    pub fn names(&self) -> Vec<&'static str> {
        let variants = Self::variants();
        self.indices().map(|i| variants[i].name).collect()
    }
}

impl<E: Choice + Default> FromIterator<E> for MultiChoice<E> {
    fn from_iter<I: IntoIterator<Item = E>>(iter: I) -> Self {
        let mut set = Self::new();
        for option in iter {
            set.insert(option);
        }
        set
    }
}

impl<E: Choice + Default> fmt::Debug for MultiChoice<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.names()).finish()
    }
}

impl<E> Setting for MultiChoice<E> {
    type Options = MultiChoiceOptions;
    const OPTIONS: MultiChoiceOptions = MultiChoiceOptions { not_empty: false };
}

impl<E: 'static> EventListener for MultiChoice<E> {}

impl<E: Choice + Default> Serialize for MultiChoice<E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let human = serializer.is_human_readable();
        let variants = Self::variants();
        let mut seq = serializer.serialize_seq(Some(self.len()))?;
        for index in self.indices() {
            let variant = &variants[index];
            seq.serialize_element(if human {
                variant.key
            } else {
                variant.binary_key
            })?;
        }
        seq.end()
    }
}

struct NamesVisitor(&'static [Variant]);

impl<'de> Visitor<'de> for NamesVisitor {
    type Value = u64;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of options")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<u64, A::Error> {
        let mut bits = 0;
        while let Some(name) = seq.next_element::<String>()? {
            // Options that no longer exist are dropped.
            if let Some(index) = self.0.iter().position(|v| v.matches(&name)) {
                bits |= bit(index);
            }
        }
        Ok(bits)
    }
}

impl<E: Choice + Default + 'static> Value for MultiChoice<E> {
    fn kind(&self) -> Kind {
        Kind::MultiChoice
    }

    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        self.bits =
            serde::Deserializer::deserialize_seq(deserializer, NamesVisitor(Self::variants()))?;
        self.normalize(field);
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        NodeValue::MultiChoice {
            value: self.names().into_iter().map(str::to_owned).collect(),
            choices: Self::variants().iter().map(|v| v.name.to_owned()).collect(),
            not_empty: field
                .options::<MultiChoiceOptions>()
                .is_some_and(|o| o.not_empty),
        }
    }

    fn normalize(&mut self, field: &Field) {
        if self.is_empty()
            && field
                .options::<MultiChoiceOptions>()
                .is_some_and(|o| o.not_empty)
        {
            self.insert(E::default());
        }
    }

    fn to_tag(&self) -> Option<String> {
        Some(self.names().join(", "))
    }
}
