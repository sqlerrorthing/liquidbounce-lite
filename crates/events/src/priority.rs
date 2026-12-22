/// Order in which handlers of one event run: **higher runs first**.
///
/// Handlers with equal priority run in registration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Priority(pub i16);

impl Priority {
    /// Runs before everything else.
    pub const FIRST: Self = Self(i16::MAX);
    pub const HIGHEST: Self = Self(1000);
    pub const HIGH: Self = Self(500);
    pub const NORMAL: Self = Self(0);
    pub const LOW: Self = Self(-500);
    pub const LOWEST: Self = Self(-1000);
    /// Runs last; meant for observing the final state of an event, not changing it.
    pub const MONITOR: Self = Self(i16::MIN);

    pub const fn new(value: i16) -> Self {
        Self(value)
    }
}

impl From<i16> for Priority {
    fn from(value: i16) -> Self {
        Self(value)
    }
}
