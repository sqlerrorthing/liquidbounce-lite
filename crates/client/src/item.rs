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
