//! Items the way modules see them.

/// A hand of the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Hand {
    #[default]
    Main,
    Off,
}

impl Hand {
    pub const fn opposite(self) -> Self {
        match self {
            Self::Main => Self::Off,
            Self::Off => Self::Main,
        }
    }
}

/// Where armor is worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorSlot {
    Head,
    Chest,
    Legs,
    Feet,
}

impl ArmorSlot {
    pub const ALL: [Self; 4] = [Self::Head, Self::Chest, Self::Legs, Self::Feet];
}

/// The items that modules tell apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ItemKind {
    Crossbow,
    ExperienceBottle,
    /// Everything else, and no item at all.
    #[default]
    Other,
}

/// Items in a slot; the default is an empty slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stack {
    pub kind: ItemKind,
    pub count: u32,
    pub damage: u32,
    /// How much damage breaks it, 0 if nothing does.
    pub max_damage: u32,
    /// Whether experience repairs it.
    pub mending: bool,
}

impl Stack {
    /// How much more damage it takes.
    pub const fn durability(&self) -> u32 {
        self.max_damage.saturating_sub(self.damage)
    }
}

/// An item as the tool to break a certain block with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tool {
    /// How fast the item itself breaks the block, 1 for a hand.
    pub destroy_speed: f32,
    /// The level of the enchantment, like [`silk_touch`](Self::silk_touch).
    pub efficiency: u32,
    pub silk_touch: u32,
    pub durability: u32,
    /// 0 for what does not break.
    pub max_damage: u32,
}

impl Tool {
    /// How fast it breaks the block with its enchantment.
    pub fn speed(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let efficiency = self.efficiency as f32;
        if self.destroy_speed > 1.0 && self.efficiency > 0 {
            self.destroy_speed + (efficiency * efficiency + 1.0).min(1024.0)
        } else {
            self.destroy_speed
        }
    }
}

/// What the player holds and wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Equipment {
    pub hotbar: [Stack; 9],
    /// The item in the main hand, which a module may have
    /// [selected silently](crate::hotbar::SilentHotbar).
    pub main_hand: Stack,
    pub off_hand: Stack,
    pub armor: [Stack; 4],
}

impl Equipment {
    /// The first slot with such an item. The offhand comes first, it needs no switch.
    pub fn find(&self, kind: ItemKind) -> Option<HandSlot> {
        if self.off_hand.kind == kind {
            return Some(HandSlot::OffHand);
        }
        let slot = self.hotbar.iter().position(|stack| stack.kind == kind)?;
        Some(HandSlot::Hotbar(slot))
    }

    pub fn stack(&self, slot: HandSlot) -> Stack {
        match slot {
            HandSlot::Hotbar(slot) => self.hotbar[slot],
            HandSlot::OffHand => self.off_hand,
        }
    }
}

/// A slot whose item the player can use; LiquidBounce's `HotbarItemSlot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandSlot {
    /// 0 to 8.
    Hotbar(usize),
    OffHand,
}

impl HandSlot {
    /// The hand that has the item once the slot is selected.
    pub const fn hand(self) -> Hand {
        match self {
            Self::Hotbar(_) => Hand::Main,
            Self::OffHand => Hand::Off,
        }
    }
}
