//! Sets of choice options; LiquidBounce's `multiEnumChoice`.

use std::fmt;
use std::marker::PhantomData;
use std::ops::{
    BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not, Sub, SubAssign,
};

use events::EventListener;
use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Serialize, Serializer};

use crate::{Choice, Field, Kind, NodeValue, Setting, Value, Variant};

/// Options of a [`MultiChoice`] and an [`OrderedChoice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MultiChoiceOptions {
    /// At least one option stays selected (the enum's default when it would be empty);
    /// the opposite of LiquidBounce's `canBeNone`.
    pub not_empty: bool,
}

/// Any number of the options of a unit-variant `#[derive(Config)]` enum, shown as a list
/// of checkboxes; LiquidBounce's `multiEnumChoice`.
///
/// Options combine into a set with `|`, and `!` selects all the others. Whatever takes a
/// set takes a single option too.
///
/// ```
/// use configuration::{Config, MultiChoice};
///
/// #[derive(Config, Debug, PartialEq)]
/// enum Target { Players, Mobs, Animals }
///
/// #[derive(Config)]
/// struct Aura {
///     #[config(not_empty, default = Target::Players | Target::Mobs)]
///     targets: MultiChoice<Target>,
/// }
///
/// let mut aura = Aura::default();
/// assert!(aura.targets.contains(Target::Mobs));
/// assert!(aura.targets.contains(Target::Players | Target::Mobs)); // all of them
/// assert!(aura.targets.intersects(Target::Mobs | Target::Animals)); // any of them
/// assert_eq!(serde_json::to_string(&aura.targets).unwrap(), r#"["Players","Mobs"]"#);
///
/// aura.targets |= Target::Animals;
/// aura.targets -= Target::Players;
/// assert_eq!(aura.targets, !Target::Players);
/// assert_eq!(aura.targets & Target::Mobs, Target::Mobs.into());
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

    /// Every option selected.
    pub fn all() -> Self {
        !Self::new()
    }

    /// Whether all of `options` are selected; always the case for none.
    pub fn contains(&self, options: impl Into<Self>) -> bool {
        let options = options.into().bits;
        self.bits & options == options
    }

    /// Whether any of `options` is selected; never the case for none.
    pub fn intersects(&self, options: impl Into<Self>) -> bool {
        self.bits & options.into().bits != 0
    }

    pub fn contains_index(&self, index: usize) -> bool {
        index < 64 && self.bits & bit(index) != 0
    }

    /// Selects `options`. Returns whether any of them was not selected before.
    pub fn insert(&mut self, options: impl Into<Self>) -> bool {
        let before = *self;
        *self |= options;
        *self != before
    }

    /// Deselects `options`. Returns whether any of them was selected.
    pub fn remove(&mut self, options: impl Into<Self>) -> bool {
        let before = *self;
        *self -= options;
        *self != before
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

impl<E: Choice> From<E> for MultiChoice<E> {
    fn from(option: E) -> Self {
        Self {
            bits: bit(option.selected()),
            _choice: PhantomData,
        }
    }
}

macro_rules! operators {
    ($($(#[$doc:meta])* $op:ident::$method:ident, $assign:ident::$assign_method:ident: |$a:ident, $b:ident| $bits:expr;)*) => {$(
        $(#[$doc])*
        impl<E, R: Into<MultiChoice<E>>> $op<R> for MultiChoice<E> {
            type Output = Self;

            fn $method(mut self, options: R) -> Self {
                self.$assign_method(options);
                self
            }
        }

        $(#[$doc])*
        impl<E, R: Into<MultiChoice<E>>> $assign<R> for MultiChoice<E> {
            fn $assign_method(&mut self, options: R) {
                let ($a, $b) = (self.bits, options.into().bits);
                self.bits = $bits;
            }
        }
    )*};
}

operators! {
    /// The options selected in either set.
    BitOr::bitor, BitOrAssign::bitor_assign: |a, b| a | b;
    /// The options selected in both sets.
    BitAnd::bitand, BitAndAssign::bitand_assign: |a, b| a & b;
    /// The options selected in just one of the sets.
    BitXor::bitxor, BitXorAssign::bitxor_assign: |a, b| a ^ b;
    /// The options selected in this set but not in the other one.
    Sub::sub, SubAssign::sub_assign: |a, b| a & !b;
}

/// The options that are not selected.
impl<E: Choice + Default> Not for MultiChoice<E> {
    type Output = Self;

    fn not(mut self) -> Self {
        // Without the bits past the last option, which would make equal sets differ.
        let count = Self::variants().len().min(64);
        self.bits = !self.bits & (u64::MAX >> (64 - count));
        self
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

/// Options of a unit-variant `#[derive(Config)]` enum in the order in which they were
/// selected; LiquidBounce's `multiEnumChoice` with a `SequencedSet`. The first one counts
/// most, for whatever they are for.
///
/// A GUI shows it like a [`MultiChoice`].
///
/// ```
/// use configuration::{Config, OrderedChoice};
///
/// #[derive(Config, Debug, PartialEq)]
/// enum Priority { Health, Distance, Age }
///
/// #[derive(Config)]
/// struct Aura {
///     #[config(not_empty, default = [Priority::Distance].into_iter().collect())]
///     priority: OrderedChoice<Priority>,
/// }
///
/// let mut aura = Aura::default();
/// aura.priority.insert(Priority::Health);
/// assert!(aura.priority.iter().eq(&[Priority::Distance, Priority::Health]));
/// ```
pub struct OrderedChoice<E>(Vec<E>);

impl<E: Choice + Default> OrderedChoice<E> {
    pub fn contains(&self, option: &E) -> bool {
        self.0
            .iter()
            .any(|selected| selected.selected() == option.selected())
    }

    /// Selects an option after those that are selected already. Returns whether it was not
    /// yet.
    pub fn insert(&mut self, option: E) -> bool {
        let is_new = !self.contains(&option);
        if is_new {
            self.0.push(option);
        }
        is_new
    }

    /// The selected options, the first selected one first.
    pub fn iter(&self) -> std::slice::Iter<'_, E> {
        self.0.iter()
    }

    fn names(&self) -> Vec<&'static str> {
        self.0.iter().map(Choice::selected_name).collect()
    }
}

impl<E: Clone> Clone for OrderedChoice<E> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<E> Default for OrderedChoice<E> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<'a, E> IntoIterator for &'a OrderedChoice<E> {
    type Item = &'a E;
    type IntoIter = std::slice::Iter<'a, E>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<E: Choice + Default> FromIterator<E> for OrderedChoice<E> {
    fn from_iter<I: IntoIterator<Item = E>>(iter: I) -> Self {
        let mut list = Self::default();
        for option in iter {
            list.insert(option);
        }
        list
    }
}

impl<E: Choice + Default> fmt::Debug for OrderedChoice<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}

impl<E> Setting for OrderedChoice<E> {
    type Options = MultiChoiceOptions;
    const OPTIONS: MultiChoiceOptions = MultiChoiceOptions { not_empty: false };
}

impl<E: Send + Sync + 'static> EventListener for OrderedChoice<E> {}

impl<E: Choice + Default> Serialize for OrderedChoice<E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let human = serializer.is_human_readable();
        serializer.collect_seq(self.0.iter().map(|option| {
            let variant = &option.variants()[option.selected()];
            if human {
                variant.key
            } else {
                variant.binary_key
            }
        }))
    }
}

impl<E: Choice + Default + Send + Sync + 'static> Value for OrderedChoice<E> {
    fn kind(&self) -> Kind {
        Kind::MultiChoice
    }

    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        let names: Vec<String> = erased_serde::deserialize(deserializer)?;
        // Options that no longer exist are dropped.
        let options = names.iter().filter_map(|name| {
            let mut option = E::default();
            option.select_name(name).then_some(option)
        });
        *self = options.collect();
        self.normalize(field);
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        let names = |names: Vec<&str>| names.into_iter().map(str::to_owned).collect();
        NodeValue::MultiChoice {
            value: names(self.names()),
            choices: names(E::default().names()),
            not_empty: is_never_empty(field),
        }
    }

    fn normalize(&mut self, field: &Field) {
        if self.0.is_empty() && is_never_empty(field) {
            self.0.push(E::default());
        }
    }

    fn to_tag(&self) -> Option<String> {
        Some(self.names().join(", "))
    }
}

fn is_never_empty(field: &Field) -> bool {
    field
        .options::<MultiChoiceOptions>()
        .is_some_and(|options| options.not_empty)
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
            not_empty: is_never_empty(field),
        }
    }

    fn normalize(&mut self, field: &Field) {
        if self.is_empty() && is_never_empty(field) {
            self.insert(E::default());
        }
    }

    fn to_tag(&self) -> Option<String> {
        Some(self.names().join(", "))
    }
}
