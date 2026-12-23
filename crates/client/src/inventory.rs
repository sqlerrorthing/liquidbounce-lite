//! Clicking in the inventory, and in other containers, the way a player does; what
//! LiquidBounce has in `utils.inventory`.
//!
//! Modules do not click themselves. Whenever the player could do something, the
//! [`InventoryManager`] asks them with an [`InventoryPlanEvent`], performs the most
//! important [chain](Chain) of clicks with the delays of its [`InventoryConstraints`], and
//! tells its module with a [`ChainPerformedEvent`]. They are asked again before each chain,
//! about the inventory as it is then, so what they planned never outlives a change of it.

use std::ops::RangeInclusive;
use std::sync::Arc;

use configuration::{Config, MultiChoice};
use events::{Ctx, Event, ListenerId};
use glam::Vec2;

use crate::request::RequestPriority;

mod hotbar_swap;
mod manager;
mod sent_clicks;

pub use hotbar_swap::HotbarSwap;
pub use manager::{InventoryCommand, InventoryManager, InventoryPacket, InventorySettings};

/// The id of the player's own menu, which is always there.
const OWN_MENU: i32 = 0;
/// The slots of the own menu that are the inventory without the hotbar. They have the same
/// numbers in both.
const OWN_INVENTORY: std::ops::Range<usize> = 9..36;
/// The first slot of the hotbar in the own menu.
const OWN_HOTBAR: usize = 36;

/// What has to be the case to click.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryRequirement {
    NoMovement,
    NoRotation,
    NotUsingItem,
    NotBreaking,
    NotDuringCombat,
}

/// When and how fast to click.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct InventoryConstraints {
    /// Before the first click.
    #[config(range = 0..=1000, default = 50..=100, suffix = "ms")]
    pub start_delay: RangeInclusive<u32>,
    /// Between two clicks.
    #[config(range = 0..=1000, default = 100..=200, suffix = "ms")]
    pub click_delay: RangeInclusive<u32>,
    /// Between the last click and closing the inventory.
    #[config(range = 0..=1000, default = 50..=100, suffix = "ms")]
    pub close_delay: RangeInclusive<u32>,
    /// How often to click on an empty slot first. Only in containers.
    #[config(range = 0..=100, default = 0..=0, suffix = "%")]
    pub miss_chance: RangeInclusive<u32>,
    /// How much longer a delay gets for each slot that the cursor has to pass: from the
    /// middle of the screen for the start delay, else from the last clicked slot.
    #[config(range = 0.0..=1.0, default = 0.2, suffix = "x")]
    pub slot_multiplier: f32,
    pub requires: MultiChoice<InventoryRequirement>,
}

impl InventoryConstraints {
    fn allow(&self, view: &InventoryView) -> bool {
        self.requires.iter().all(|requirement| match requirement {
            InventoryRequirement::NoMovement => !view.moving,
            InventoryRequirement::NoRotation => !view.rotating,
            InventoryRequirement::NotUsingItem => !view.using_item,
            InventoryRequirement::NotBreaking => !view.breaking,
            InventoryRequirement::NotDuringCombat => !view.in_combat,
        })
    }
}

/// Items in a slot of a menu; the default is an empty slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MenuStack {
    /// Stands for the item and all its components: the game's hash of them.
    pub item: i32,
    /// 0 if the slot is empty.
    pub count: u32,
}

impl MenuStack {
    pub const fn is_empty(self) -> bool {
        self.count == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuSlot {
    /// The upper left corner on the screen of the menu, in pixels.
    pub position: Vec2,
    pub stack: MenuStack,
    /// Whether it belongs to the container, not to the player.
    pub in_container: bool,
}

/// The slots that the player can click: those of the open container, or the own ones.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Menu {
    pub id: i32,
    /// Whether these are the player's own slots. The id alone does not tell, as the
    /// creative inventory has the same.
    pub is_own: bool,
    pub slots: Vec<MenuSlot>,
    /// What is on the cursor.
    pub carried: MenuStack,
}

impl Menu {
    /// Where opening puts the cursor.
    fn center(&self) -> Vec2 {
        let positions = || self.slots.iter().map(|slot| slot.position);
        let min = positions().reduce(Vec2::min).unwrap_or_default();
        let max = positions().reduce(Vec2::max).unwrap_or_default();
        (min + max) / 2.0 + 8.0
    }

    fn stack(&self, slot: usize) -> MenuStack {
        self.slots.get(slot).map_or_default(|slot| slot.stack)
    }

    /// The first empty one of `slots`.
    fn find_empty(&self, slots: std::ops::Range<usize>) -> Option<usize> {
        let mut slots = slots.filter(|slot| *slot < self.slots.len());
        slots.find(|slot| self.stack(*slot).is_empty())
    }
}

/// What is on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Screen {
    /// Only the world.
    #[default]
    None,
    /// The player's inventory.
    Inventory,
    /// Another screen with slots.
    Container,
    Other,
}

/// All that matters for clicks.
#[derive(Debug, Clone, PartialEq, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct InventoryView {
    pub menu: Menu,
    pub screen: Screen,
    /// Whether the inventory key opens something else, like the inventory of a horse.
    pub server_controlled: bool,
    /// The hotbar slot the player uses for the server.
    pub selected_slot: usize,
    pub moving: bool,
    pub rotating: bool,
    pub using_item: bool,
    pub breaking: bool,
    pub in_combat: bool,
}

/// What a click does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickKind {
    /// Takes the items on the cursor, or puts them down.
    Pickup,
    /// Collects the same items on the cursor.
    PickupAll,
    /// Moves the items to the other part of the menu.
    QuickMove,
    /// Exchanges the items with those in a slot of the hotbar.
    Swap { hotbar: usize },
    /// Drops all items of the slot.
    Throw,
}

/// A click on a slot; LiquidBounce's `InventoryAction.Click`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Click {
    /// The container's id, `None` for the player's inventory.
    pub container: Option<i32>,
    /// The number of the slot in the menu.
    pub slot: usize,
    pub kind: ClickKind,
}

impl Click {
    const fn menu_id(&self) -> i32 {
        match self.container {
            Some(id) => id,
            None => OWN_MENU,
        }
    }
}

/// Clicks that are performed in order, without others between them.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    pub constraints: InventoryConstraints,
    pub clicks: Vec<Click>,
    pub priority: RequestPriority,
}

impl Chain {
    fn needs_inventory(&self) -> bool {
        self.clicks.iter().any(|click| click.container.is_none())
    }
}

/// Asks what to do in the inventory. Handlers [request](Self::request) a chain that is
/// right for what the inventory looks like now.
#[derive(Event, Debug)]
pub struct InventoryPlanEvent {
    pub view: Arc<InventoryView>,
    requests: Vec<(ListenerId, Chain)>,
}

impl InventoryPlanEvent {
    fn new(view: Arc<InventoryView>) -> Self {
        Self {
            view,
            requests: Vec::new(),
        }
    }

    pub fn request<T: 'static>(&mut self, cx: &Ctx<'_, T>, chain: Chain) {
        self.requests.push((cx.listener_id(), chain));
    }
}

/// The last click of a chain was sent.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainPerformedEvent {
    requester: ListenerId,
}

impl ChainPerformedEvent {
    /// Whether the listener has requested the chain.
    pub fn is_for<T: 'static>(&self, cx: &Ctx<'_, T>) -> bool {
        self.requester == cx.listener_id()
    }
}
