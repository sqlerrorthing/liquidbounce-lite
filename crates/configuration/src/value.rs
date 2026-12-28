use std::any::Any;
use std::ops::RangeInclusive;

use events::{Ctx, EventListener};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Choice, Field, Group, NodeValue, NumberOptions, Setting, TextOptions};

/// What kind of value something is; LiquidBounce's `ValueType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Kind {
    Bool,
    Int,
    Float,
    /// A `RangeInclusive` of integers (LiquidBounce's `intRange`).
    IntRange,
    /// A `RangeInclusive` of floats (LiquidBounce's `floatRange`).
    FloatRange,
    Text,
    /// A [`Color`](crate::Color).
    Color,
    /// A [`Curve`](crate::Curve).
    Curve,
    /// A [`Key`](crate::Key), or none (LiquidBounce's `key`).
    Key,
    /// Any number of options of a choice ([`MultiChoice`](crate::MultiChoice),
    /// LiquidBounce's `multiEnumChoice`).
    MultiChoice,
    /// One of a fixed set of names (a unit-variant enum).
    Choice,
    /// One of a set of named groups (an enum whose variants wrap configs).
    Mode,
    Group,
    Toggle,
    List,
    /// A value type of your own, exported as [`NodeValue::Custom`].
    Custom,
}

/// A configurable value.
///
/// Every value is an [`EventListener`]: plain data has no hooks, groups subscribe their
/// fields as children, and a mode subscribes every mode (each running only while it is
/// selected). A child only runs while its parent runs.
///
/// Values serialize with serde (through [`erased_serde`], so `dyn Value` works) and
/// deserialize *in place*, so loading a partial document keeps every value it does not
/// mention.
///
/// Implemented for `bool`, integers, floats, `String`, `Option<Key>`, `Vec<T>`,
/// [`Toggleable<T>`](crate::Toggleable), and by `#[derive(Config)]`. Implement it (and
/// [`Setting`]) by hand for custom value types.
pub trait Value: EventListener + erased_serde::Serialize + Any {
    fn kind(&self) -> Kind;

    /// Overwrites the value (or the parts of it present in the input) from `deserializer`.
    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error>;

    /// The schema form of the value, including metadata from `field`'s options.
    fn export(&self, field: &Field) -> NodeValue;

    /// Brings the value back within `field`'s options (clamps to the range, ...).
    fn normalize(&mut self, field: &Field) {
        let _ = field;
    }

    /// Short text for an array list, like a module's tag
    /// (LiquidBounce's `getTagValue`): numbers and text show themselves, a choice or
    /// mode its selected name.
    fn to_tag(&self) -> Option<String> {
        None
    }

    fn as_group(&self) -> Option<&dyn Group> {
        None
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        None
    }

    /// The items of a list, which paths reach by their index (`texts.0.size`).
    fn item(&self, index: usize) -> Option<&dyn Value> {
        let _ = index;
        None
    }

    fn item_mut(&mut self, index: usize) -> Option<&mut dyn Value> {
        let _ = index;
        None
    }

    fn as_choice(&self) -> Option<&dyn Choice> {
        None
    }

    fn as_choice_mut(&mut self) -> Option<&mut dyn Choice> {
        None
    }

    /// Calls the [`ToggleHooks`](crate::ToggleHooks) of the value, if it has them;
    /// implemented by `#[derive(Config)]`.
    #[doc(hidden)]
    fn toggled(&mut self, enabled: bool, cx: &mut Ctx<'_, Self>)
    where
        Self: Sized,
    {
        let _ = (enabled, cx);
    }
}

impl dyn Value {
    pub fn is<T: Value>(&self) -> bool {
        (self as &dyn Any).is::<T>()
    }

    pub fn downcast_ref<T: Value>(&self) -> Option<&T> {
        (self as &dyn Any).downcast_ref()
    }

    pub fn downcast_mut<T: Value>(&mut self) -> Option<&mut T> {
        (self as &mut dyn Any).downcast_mut()
    }
}

impl Value for bool {
    fn kind(&self) -> Kind {
        Kind::Bool
    }

    fn deserialize_in_place<'de>(
        &mut self,
        _: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        *self = erased_serde::deserialize(deserializer)?;
        Ok(())
    }

    fn export(&self, _: &Field) -> NodeValue {
        NodeValue::Bool { value: *self }
    }
}

macro_rules! numbers {
    ($kind:ident, $node:ident: $($ty:ty),*) => {$(
        impl Value for $ty {
            fn kind(&self) -> Kind {
                Kind::$kind
            }

            fn deserialize_in_place<'de>(
                &mut self,
                field: &Field,
                deserializer: &mut dyn erased_serde::Deserializer<'de>,
            ) -> Result<(), erased_serde::Error> {
                *self = erased_serde::deserialize(deserializer)?;
                self.normalize(field);
                Ok(())
            }

            fn export(&self, field: &Field) -> NodeValue {
                let options = field.options::<NumberOptions<$ty>>().unwrap_or(&NumberOptions::NONE);
                $node(
                    *self,
                    options.range.as_ref().map(|r| *r.start()),
                    options.range.as_ref().map(|r| *r.end()),
                    options.step,
                    options.suffix,
                )
            }

            fn normalize(&mut self, field: &Field) {
                if let Some(range) = field.options::<NumberOptions<$ty>>().and_then(|o| o.range.as_ref()) {
                    *self = (*self).clamp(*range.start(), *range.end());
                }
            }

            fn to_tag(&self) -> Option<String> {
                Some(self.to_string())
            }
        }
    )*};
}

fn int_node<T: TryInto<i64>>(
    value: T,
    min: Option<T>,
    max: Option<T>,
    step: Option<T>,
    suffix: Option<&str>,
) -> NodeValue {
    let int = |v: T| v.try_into().unwrap_or(i64::MAX);
    NodeValue::Int {
        value: int(value),
        min: min.map(int),
        max: max.map(int),
        step: step.map(int),
        suffix: suffix.map(str::to_owned),
    }
}

fn float_node<T: Into<f64>>(
    value: T,
    min: Option<T>,
    max: Option<T>,
    step: Option<T>,
    suffix: Option<&str>,
) -> NodeValue {
    NodeValue::Float {
        value: value.into(),
        min: min.map(Into::into),
        max: max.map(Into::into),
        step: step.map(Into::into),
        suffix: suffix.map(str::to_owned),
    }
}

numbers!(Int, int_node: u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);
numbers!(Float, float_node: f32, f64);

/// A range with both ends inside the field's `range` (LiquidBounce's `intRange` and
/// `floatRange`): `#[config(range = 0..=20, default = 4..=8)] cps: RangeInclusive<u32>`.
macro_rules! ranges {
    ($kind:ident, $node:ident: $($ty:ty),*) => {$(
        impl Setting for RangeInclusive<$ty> {
            type Options = NumberOptions<$ty>;
            const OPTIONS: Self::Options = NumberOptions::NONE;
        }

        impl Value for RangeInclusive<$ty> {
            fn kind(&self) -> Kind {
                Kind::$kind
            }

            fn deserialize_in_place<'de>(
                &mut self,
                field: &Field,
                deserializer: &mut dyn erased_serde::Deserializer<'de>,
            ) -> Result<(), erased_serde::Error> {
                *self = erased_serde::deserialize(deserializer)?;
                self.normalize(field);
                Ok(())
            }

            fn export(&self, field: &Field) -> NodeValue {
                let options = field.options::<NumberOptions<$ty>>().unwrap_or(&NumberOptions::NONE);
                $node(
                    *self.start(),
                    *self.end(),
                    options.range.as_ref().map(|r| *r.start()),
                    options.range.as_ref().map(|r| *r.end()),
                    options.step,
                    options.suffix,
                )
            }

            fn normalize(&mut self, field: &Field) {
                let (mut start, mut end) = (*self.start(), *self.end());
                if start > end {
                    std::mem::swap(&mut start, &mut end);
                }
                if let Some(range) = field.options::<NumberOptions<$ty>>().and_then(|o| o.range.as_ref()) {
                    start = start.clamp(*range.start(), *range.end());
                    end = end.clamp(*range.start(), *range.end());
                }
                *self = start..=end;
            }

            fn to_tag(&self) -> Option<String> {
                Some(format!("{}-{}", self.start(), self.end()))
            }
        }
    )*};
}

fn int_range_node<T: TryInto<i64>>(
    start: T,
    end: T,
    min: Option<T>,
    max: Option<T>,
    step: Option<T>,
    suffix: Option<&str>,
) -> NodeValue {
    let int = |v: T| v.try_into().unwrap_or(i64::MAX);
    NodeValue::IntRange {
        value: [int(start), int(end)],
        min: min.map(int),
        max: max.map(int),
        step: step.map(int),
        suffix: suffix.map(str::to_owned),
    }
}

fn float_range_node<T: Into<f64>>(
    start: T,
    end: T,
    min: Option<T>,
    max: Option<T>,
    step: Option<T>,
    suffix: Option<&str>,
) -> NodeValue {
    NodeValue::FloatRange {
        value: [start.into(), end.into()],
        min: min.map(Into::into),
        max: max.map(Into::into),
        step: step.map(Into::into),
        suffix: suffix.map(str::to_owned),
    }
}

ranges!(IntRange, int_range_node: u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);
ranges!(FloatRange, float_range_node: f32, f64);

impl Value for String {
    fn kind(&self) -> Kind {
        Kind::Text
    }

    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        *self = erased_serde::deserialize(deserializer)?;
        self.normalize(field);
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        let options = field.options::<TextOptions>().unwrap_or(&TextOptions::NONE);
        NodeValue::Text {
            value: self.clone(),
            max_chars: options.max_chars,
            multiline: options.multiline,
        }
    }

    fn normalize(&mut self, field: &Field) {
        if let Some(max) = field.options::<TextOptions>().and_then(|o| o.max_chars)
            && let Some((cut, _)) = self.char_indices().nth(max)
        {
            self.truncate(cut);
        }
    }

    fn to_tag(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.clone())
    }
}

/// A list; the field's options apply to every item.
impl<T> Value for Vec<T>
where
    T: Value + Setting + Serialize + DeserializeOwned,
{
    fn kind(&self) -> Kind {
        Kind::List
    }

    fn deserialize_in_place<'de>(
        &mut self,
        field: &Field,
        deserializer: &mut dyn erased_serde::Deserializer<'de>,
    ) -> Result<(), erased_serde::Error> {
        *self = erased_serde::deserialize(deserializer)?;
        self.normalize(field);
        Ok(())
    }

    fn export(&self, field: &Field) -> NodeValue {
        NodeValue::List {
            items: self.iter().map(|item| item.export(field)).collect(),
        }
    }

    fn normalize(&mut self, field: &Field) {
        for item in self {
            item.normalize(field);
        }
    }

    fn item(&self, index: usize) -> Option<&dyn Value> {
        self.get(index).map(|item| item as &dyn Value)
    }

    fn item_mut(&mut self, index: usize) -> Option<&mut dyn Value> {
        self.get_mut(index).map(|item| item as &mut dyn Value)
    }
}
