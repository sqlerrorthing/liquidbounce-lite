//! Key and mouse input for module binds.

/// Where a bind's key lives.
#[derive(configuration::Config, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputDevice {
    Keyboard,
    Mouse,
}

/// What happened to a key or button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputAction {
    Press,
    /// The key is still held (keyboards repeat, mice do not).
    Repeat,
    Release,
}

/// A key or mouse button event, for [`ModuleManager::handle_input`](crate::ModuleManager::handle_input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Input {
    pub device: InputDevice,
    /// Key or mouse button code, see [`keys`](crate::keys).
    pub key: i32,
    pub action: InputAction,
}

impl Input {
    pub const fn key(key: i32, action: InputAction) -> Self {
        Self {
            device: InputDevice::Keyboard,
            key,
            action,
        }
    }

    pub const fn mouse(button: i32, action: InputAction) -> Self {
        Self {
            device: InputDevice::Mouse,
            key: button,
            action,
        }
    }
}
