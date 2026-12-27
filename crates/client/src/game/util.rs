//! Values that are not about the game.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// An object of the game that has no class here. Only the game makes them.
#[derive(Clone)]
pub struct RawObject(Arc<dyn Any + Send + Sync>);

impl RawObject {
    /// Called by the game.
    pub fn new(object: impl Any + Send + Sync) -> Self {
        Self(Arc::new(object))
    }

    /// Called by the game, with the type it has given to [`new`](Self::new).
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

/// Whether it is the very same object.
impl PartialEq for RawObject {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for RawObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawObject")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}

/// Bits in groups of 64, the first one in the lowest bit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet(pub Vec<u64>);

impl BitSet {
    pub fn contains(&self, bit: usize) -> bool {
        let group = self.0.get(bit / 64);
        group.is_some_and(|group| group & (1 << (bit % 64)) != 0)
    }
}
