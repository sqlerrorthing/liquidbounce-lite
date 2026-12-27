//! Items, with all that makes them different.

use super::{DataComponent, DataComponentType, Item};

/// Items in a slot, in a hand or on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStack {
    pub item: Item,
    pub count: i32,
    /// What is different from the item itself.
    pub components: DataComponentPatch,
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        item: Item::AIR,
        count: 0,
        components: DataComponentPatch {
            set: Vec::new(),
            removed: Vec::new(),
        },
    };

    pub fn new(item: Item, count: i32) -> Self {
        Self {
            item,
            count,
            ..Self::EMPTY
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count <= 0 || self.item == Item::AIR
    }
}

/// Changes to the components that an item has by default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataComponentPatch {
    pub set: Vec<DataComponent>,
    pub removed: Vec<DataComponentType>,
}

impl DataComponentPatch {
    /// The component of this type, if it is set.
    pub fn get(&self, component: &DataComponentType) -> Option<&DataComponent> {
        self.set.iter().find(|set| set.kind() == *component)
    }
}
