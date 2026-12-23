//! Clicking in the player's inventory without opening it; what LiquidBounce's
//! `InventoryManager` and `AnchoredHotbarSwapController` do for a module that needs an
//! item from the inventory in the hotbar.

use std::ops::RangeInclusive;

use configuration::{Config, MultiChoice};

use crate::action::PlayerAction;
use crate::event::InventoryEvent;

/// How long a tick is.
const TICK_MILLIS: f32 = 50.0;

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
    /// How much longer a delay gets for each slot that the cursor has to pass: from the
    /// middle of the screen for the start delay, else from the last clicked slot.
    #[config(range = 0.0..=1.0, default = 0.2, suffix = "x")]
    pub slot_multiplier: f32,
    pub requires: MultiChoice<InventoryRequirement>,
}

impl InventoryConstraints {
    fn allow(&self, event: &InventoryEvent, in_combat: bool) -> bool {
        let required = |requirement| self.requires.contains(&requirement);
        !(event.moving && required(InventoryRequirement::NoMovement)
            || event.rotating && required(InventoryRequirement::NoRotation)
            || event.using_item && required(InventoryRequirement::NotUsingItem)
            || event.breaking && required(InventoryRequirement::NotBreaking)
            || in_combat && required(InventoryRequirement::NotDuringCombat))
    }
}

/// Where the middle of a slot is on the inventory's screen, in slots.
fn position(slot: usize) -> (f32, f32) {
    /// How far apart they are, in pixels.
    const SPACING: f32 = 18.0;
    /// Of the first slot and of the hotbar.
    const TOP: (f32, f32) = (84.0 / SPACING, 142.0 / SPACING);

    #[allow(clippy::cast_precision_loss)]
    let (column, row) = ((slot % 9) as f32, (slot / 9) as f32);
    let top = if slot < 9 { TOP.1 } else { TOP.0 + row - 1.0 };
    (column, top)
}

/// Where the cursor is when the inventory opens: in the middle of its slots.
const MIDDLE: (f32, f32) = (73.0 / 18.0, 75.0 / 18.0);

/// The first exchange, which is done again to put the items back.
#[derive(Debug, Clone, Copy)]
struct Swap {
    slot: usize,
    hotbar: usize,
}

/// Brings items from the inventory to the hotbar, always to the same slot of it, and puts
/// the first one back when it is not needed any more.
#[derive(Debug, Default)]
pub struct HotbarSwap {
    /// The slot in the inventory with the wanted item.
    wanted: Option<usize>,
    swapped: Option<Swap>,
    /// Since the item was needed for the last time.
    idle_ticks: u32,
    /// What is left of the delay before the next click.
    delay: Option<f32>,
    /// The slot that was clicked last, as long as the server takes the inventory for open.
    clicked: Option<usize>,
    /// What is left until the inventory gets closed.
    close_in: f32,
}

impl HotbarSwap {
    /// Wants the item in this slot of the inventory, 9 to 35.
    pub fn request(&mut self, slot: usize) {
        self.wanted = Some(slot);
        self.keep();
    }

    /// Wants nothing from the inventory.
    pub fn clear_request(&mut self) {
        self.wanted = None;
    }

    /// The item that was swapped is still in use.
    pub fn keep(&mut self) {
        self.idle_ticks = 0;
    }

    /// Forgets everything, and leaves the items where they are. Returns what is left to do.
    pub fn reset(&mut self) -> Option<PlayerAction> {
        let is_open = self.clicked.is_some();
        *self = Self::default();
        is_open.then_some(PlayerAction::CloseInventory)
    }

    /// Goes on by a tick. An item goes back once it was not needed for `swap_back` ticks.
    pub fn tick(
        &mut self,
        event: &InventoryEvent,
        in_combat: bool,
        constraints: &InventoryConstraints,
        swap_back: u32,
    ) -> Option<PlayerAction> {
        let Some(swap) = self.next_swap(event, swap_back) else {
            self.delay = None;
            return self.close(event);
        };
        if !event.clickable || !constraints.allow(event, in_combat) {
            self.delay = None;
            return self.close(event);
        }

        let left = match self.delay {
            Some(left) => left - TICK_MILLIS,
            None => self.travel_time(swap.slot, constraints),
        };
        if left > 0.0 {
            self.delay = Some(left);
            return None;
        }
        self.delay = None;
        self.clicked = Some(swap.slot);
        self.close_in = random(&constraints.click_delay) + random(&constraints.close_delay);
        if self.wanted.take().is_some() {
            // Only the first item has a place to go back to.
            let first = self.swapped.map_or(swap.slot, |swapped| swapped.slot);
            self.swapped = Some(Swap {
                slot: first,
                ..swap
            });
            self.idle_ticks = 0;
        } else {
            self.swapped = None;
        }
        Some(PlayerAction::SwapSlots {
            slot: swap.slot,
            hotbar: swap.hotbar,
        })
    }

    fn next_swap(&mut self, event: &InventoryEvent, swap_back: u32) -> Option<Swap> {
        if let Some(slot) = self.wanted {
            let hotbar = match self.swapped {
                Some(swapped) => swapped.hotbar,
                None => event.empty_hotbar_slot.unwrap_or(event.selected_slot),
            };
            return Some(Swap { slot, hotbar });
        }
        let swapped = self.swapped?;
        self.idle_ticks += 1;
        (self.idle_ticks > swap_back).then_some(swapped)
    }

    /// How long the cursor takes to a slot.
    fn travel_time(&self, slot: usize, constraints: &InventoryConstraints) -> f32 {
        let to = position(slot);
        let (from, delay) = match self.clicked {
            Some(clicked) => (position(clicked), &constraints.click_delay),
            None => (MIDDLE, &constraints.start_delay),
        };
        let distance = (to.0 - from.0).hypot(to.1 - from.1);
        random(delay) + random(delay) * distance * constraints.slot_multiplier
    }

    fn close(&mut self, event: &InventoryEvent) -> Option<PlayerAction> {
        self.clicked?;
        self.close_in -= TICK_MILLIS;
        // The user closes it if it is on the screen.
        if self.close_in > 0.0 || event.inventory_open {
            return None;
        }
        self.clicked = None;
        event.clickable.then_some(PlayerAction::CloseInventory)
    }
}

#[allow(clippy::cast_precision_loss)]
fn random(millis: &RangeInclusive<u32>) -> f32 {
    fastrand::u32(millis.clone()) as f32
}
