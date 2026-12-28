//! Keys and mouse buttons; LiquidBounce's `key(...)`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{Field, Kind, NodeValue, Setting, Value, keys};

/// Where a key is.
#[derive(crate::Config, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputDevice {
    Keyboard,
    Mouse,
}

/// A key of the keyboard or a button of the mouse. Modifiers such as Ctrl are keys like any
/// other.
///
/// The value of a setting is an `Option<Key>`, as there may be none:
/// `#[config(default = Some(Key::keyboard(keys::LEFT_CONTROL)))] key: Option<Key>`.
/// Serializes as its [name](keys::name), such as `"Left Ctrl"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Key {
    pub device: InputDevice,
    /// One of the [`keys`].
    pub code: i32,
}

impl Key {
    pub const fn keyboard(code: i32) -> Self {
        Self {
            device: InputDevice::Keyboard,
            code,
        }
    }

    pub const fn mouse(button: i32) -> Self {
        Self {
            device: InputDevice::Mouse,
            code: button,
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&keys::name(self.device, self.code))
    }
}

/// Why a key did not parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseKeyError(String);

impl fmt::Display for ParseKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not the name of a key", self.0)
    }
}

impl std::error::Error for ParseKeyError {}

impl FromStr for Key {
    type Err = ParseKeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (device, code) = keys::parse(s).ok_or_else(|| ParseKeyError(s.to_owned()))?;
        Ok(Self { device, code })
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        keys::name(key.device, key.code)
    }
}

impl TryFrom<String> for Key {
    type Error = ParseKeyError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        name.parse()
    }
}

impl Setting for Option<Key> {
    type Options = ();
    const OPTIONS: () = ();
}

impl Value for Option<Key> {
    fn kind(&self) -> Kind {
        Kind::Key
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
        NodeValue::Key { value: *self }
    }

    fn to_tag(&self) -> Option<String> {
        self.map(String::from)
    }
}
