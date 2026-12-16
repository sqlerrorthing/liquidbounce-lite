use std::any::Any;

use events::Subscriber;
use serde::{Deserialize, Serialize};

use crate::codec;
use crate::{Choice, ErrorKind, Errors, Field, Group, NodeValue};

/// What kind of value something is; LiquidBounce's `ValueType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bool,
    Int,
    Float,
    Text,
    /// One of a fixed set of names (a unit-variant enum).
    Choice,
    /// One of a set of named groups (an enum whose variants wrap configs).
    Mode,
    Group,
    Toggle,
    List,
}

/// A configurable value.
///
/// Implemented for `bool`, integers, floats, `String`, `Vec<T>`, [`Toggleable<T>`],
/// and by `#[derive(Config)]` for structs and enums. Implement it by hand for custom
/// value types (colors, key binds, ...).
///
/// [`Toggleable<T>`]: crate::Toggleable
pub trait Value: Any + Send {
    fn kind(&self) -> Kind;

    /// Writes the binary form of the value. The container frames it, so the value does
    /// not need to store its own length.
    fn encode(&self, out: &mut Vec<u8>);

    /// Reads what [`encode`](Value::encode) wrote. On failure, push to `errors` and
    /// leave the value as it was (or valid, at least).
    fn decode(&mut self, bytes: &[u8], field: &Field, errors: &mut Errors);

    /// The schema form of the value, including metadata from `field`.
    fn export(&self, field: &Field) -> NodeValue;

    /// Applies a schema value.
    fn import(&mut self, value: &NodeValue, field: &Field, errors: &mut Errors);

    /// Brings the value back within the limits of `field` (e.g. clamps to its range).
    fn normalize(&mut self, field: &Field) {
        let _ = field;
    }

    fn as_group(&self) -> Option<&dyn Group> {
        None
    }

    fn as_group_mut(&mut self) -> Option<&mut dyn Group> {
        None
    }

    fn as_choice(&self) -> Option<&dyn Choice> {
        None
    }

    fn as_choice_mut(&mut self) -> Option<&mut dyn Choice> {
        None
    }

    /// Whether the event hooks inside this value run (e.g. a [`Toggleable`] is enabled).
    ///
    /// [`Toggleable`]: crate::Toggleable
    fn is_active(&self) -> bool {
        true
    }

    /// Subscribes the event hooks of this value and of the values inside it.
    fn subscribe_hooks(sub: &mut Subscriber<'_, Self>)
    where
        Self: Sized,
    {
        let _ = sub;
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

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn decode(&mut self, bytes: &[u8], _: &Field, errors: &mut Errors) {
        match bytes {
            [0] => *self = false,
            [1] => *self = true,
            [] => errors.push(ErrorKind::UnexpectedEof),
            [_] => errors.push(ErrorKind::OutOfRange),
            _ => errors.push(ErrorKind::TrailingBytes),
        }
    }

    fn export(&self, _: &Field) -> NodeValue {
        NodeValue::Bool { value: *self }
    }

    fn import(&mut self, value: &NodeValue, _: &Field, errors: &mut Errors) {
        match value {
            NodeValue::Bool { value } => *self = *value,
            other => errors.mismatch(Kind::Bool, other),
        }
    }
}

fn int_range(field: &Field) -> (Option<i64>, Option<i64>) {
    match field.range {
        Some((min, max)) => (Some(min as i64), Some(max as i64)),
        None => (None, None),
    }
}

macro_rules! int_values {
    ($($ty:ty => $write:ident, $read:ident;)*) => {$(
        impl Value for $ty {
            fn kind(&self) -> Kind {
                Kind::Int
            }

            fn encode(&self, out: &mut Vec<u8>) {
                codec::$write(out, *self as _);
            }

            fn decode(&mut self, bytes: &[u8], field: &Field, errors: &mut Errors) {
                let mut input = bytes;
                let Some(raw) = codec::$read(&mut input) else {
                    return errors.push(ErrorKind::UnexpectedEof);
                };
                if !input.is_empty() {
                    return errors.push(ErrorKind::TrailingBytes);
                }
                match <$ty>::try_from(raw) {
                    Ok(value) => {
                        *self = value;
                        self.normalize(field);
                    }
                    Err(_) => errors.push(ErrorKind::OutOfRange),
                }
            }

            fn export(&self, field: &Field) -> NodeValue {
                let (min, max) = int_range(field);
                NodeValue::Int {
                    value: i64::try_from(*self).unwrap_or(i64::MAX),
                    min,
                    max,
                    step: field.step.map(|s| s as i64),
                    suffix: field.suffix.map(str::to_owned),
                }
            }

            fn import(&mut self, value: &NodeValue, field: &Field, errors: &mut Errors) {
                let NodeValue::Int { value, .. } = value else {
                    return errors.mismatch(Kind::Int, value);
                };
                match <$ty>::try_from(*value) {
                    Ok(value) => {
                        *self = value;
                        self.normalize(field);
                    }
                    Err(_) => errors.push(ErrorKind::OutOfRange),
                }
            }

            fn normalize(&mut self, field: &Field) {
                if let Some((min, max)) = field.range {
                    // `as` from f64 saturates, so out-of-type bounds are fine.
                    *self = (*self).clamp(min.ceil() as $ty, max.floor() as $ty);
                }
            }
        }
    )*};
}

int_values! {
    u8 => write_varint, read_varint;
    u16 => write_varint, read_varint;
    u32 => write_varint, read_varint;
    u64 => write_varint, read_varint;
    usize => write_varint, read_varint;
    i8 => write_zigzag, read_zigzag;
    i16 => write_zigzag, read_zigzag;
    i32 => write_zigzag, read_zigzag;
    i64 => write_zigzag, read_zigzag;
    isize => write_zigzag, read_zigzag;
}

macro_rules! float_values {
    ($($ty:ty),*) => {$(
        impl Value for $ty {
            fn kind(&self) -> Kind {
                Kind::Float
            }

            fn encode(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }

            fn decode(&mut self, bytes: &[u8], field: &Field, errors: &mut Errors) {
                match bytes.try_into() {
                    Ok(raw) => {
                        let value = <$ty>::from_le_bytes(raw);
                        if value.is_nan() {
                            return errors.push(ErrorKind::OutOfRange);
                        }
                        *self = value;
                        self.normalize(field);
                    }
                    Err(_) if bytes.len() < size_of::<$ty>() => errors.push(ErrorKind::UnexpectedEof),
                    Err(_) => errors.push(ErrorKind::TrailingBytes),
                }
            }

            fn export(&self, field: &Field) -> NodeValue {
                NodeValue::Float {
                    value: f64::from(*self),
                    min: field.range.map(|r| r.0),
                    max: field.range.map(|r| r.1),
                    step: field.step,
                    suffix: field.suffix.map(str::to_owned),
                }
            }

            fn import(&mut self, value: &NodeValue, field: &Field, errors: &mut Errors) {
                let value = match value {
                    NodeValue::Float { value, .. } => *value,
                    NodeValue::Int { value, .. } => *value as f64,
                    other => return errors.mismatch(Kind::Float, other),
                };
                if value.is_nan() {
                    return errors.push(ErrorKind::OutOfRange);
                }
                *self = value as $ty;
                self.normalize(field);
            }

            fn normalize(&mut self, field: &Field) {
                if let Some((min, max)) = field.range {
                    *self = self.clamp(min as $ty, max as $ty);
                }
            }
        }
    )*};
}

float_values!(f32, f64);

impl Value for String {
    fn kind(&self) -> Kind {
        Kind::Text
    }

    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }

    fn decode(&mut self, bytes: &[u8], _: &Field, errors: &mut Errors) {
        match std::str::from_utf8(bytes) {
            Ok(text) => text.clone_into(self),
            Err(_) => errors.push(ErrorKind::InvalidUtf8),
        }
    }

    fn export(&self, _: &Field) -> NodeValue {
        NodeValue::Text {
            value: self.clone(),
        }
    }

    fn import(&mut self, value: &NodeValue, _: &Field, errors: &mut Errors) {
        match value {
            NodeValue::Text { value } => value.clone_into(self),
            other => errors.mismatch(Kind::Text, other),
        }
    }
}

/// A list; every item is framed by its length.
impl<T: Value + Default> Value for Vec<T> {
    fn kind(&self) -> Kind {
        Kind::List
    }

    fn encode(&self, out: &mut Vec<u8>) {
        for item in self {
            codec::write_framed(out, |out| item.encode(out));
        }
    }

    fn decode(&mut self, bytes: &[u8], field: &Field, errors: &mut Errors) {
        let mut input = bytes;
        let mut items = Vec::new();
        while !input.is_empty() {
            let Some(payload) = codec::read_framed(&mut input) else {
                return errors.push(ErrorKind::UnexpectedEof);
            };
            let mut item = T::default();
            let index = items.len().to_string();
            errors.scope(&index, |errors| item.decode(payload, field, errors));
            items.push(item);
        }
        *self = items;
    }

    fn export(&self, field: &Field) -> NodeValue {
        NodeValue::List {
            items: self.iter().map(|item| item.export(field)).collect(),
        }
    }

    fn import(&mut self, value: &NodeValue, field: &Field, errors: &mut Errors) {
        let NodeValue::List { items } = value else {
            return errors.mismatch(Kind::List, value);
        };
        *self = items
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let mut item = T::default();
                errors.scope(&index.to_string(), |errors| {
                    item.import(node, field, errors)
                });
                item
            })
            .collect();
    }

    fn normalize(&mut self, field: &Field) {
        for item in self {
            item.normalize(field);
        }
    }
}
