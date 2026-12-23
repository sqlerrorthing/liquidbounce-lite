use configuration::Config;
use events::Ctx;
use module::handlers;

use super::{
    Chain, ChainPerformedEvent, Click, ClickKind, InventoryConstraints, InventoryPlanEvent,
    OWN_HOTBAR,
};
use crate::event::{GameTickEvent, WorldChangeEvent};
use crate::request::RequestPriority;

/// An exchange of a slot of the inventory with one of the hotbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Swap {
    slot: usize,
    hotbar: usize,
}

/// Brings items from the inventory to the hotbar, always to the same slot of it, and puts
/// the first one back when nothing was needed for a while; LiquidBounce's
/// `AnchoredHotbarSwapController`.
#[derive(Config, Debug)]
pub struct HotbarSwap {
    pub constraints: InventoryConstraints,
    /// The slot in the inventory with the wanted item.
    #[config(skip)]
    requested: Option<usize>,
    /// The first exchange, which done again puts the items back.
    #[config(skip)]
    anchor: Option<Swap>,
    /// What was planned last, and whether that puts the items back.
    #[config(skip)]
    planned: Option<(Swap, bool)>,
    /// Since the item was needed for the last time.
    #[config(skip)]
    idle_ticks: u32,
    /// How long to wait before the items go back.
    #[config(skip)]
    swap_back: u32,
}

impl HotbarSwap {
    /// Wants the item in this slot of the inventory, 9 to 35, in the hotbar, until it was
    /// not [needed](Self::keep) for `swap_back` ticks.
    pub fn request(&mut self, slot: usize, swap_back: u32) {
        self.requested = Some(slot);
        self.keep(swap_back);
    }

    /// Wants nothing from the inventory.
    pub fn clear_request(&mut self) {
        self.requested = None;
    }

    /// The item that was swapped is still in use.
    pub fn keep(&mut self, swap_back: u32) {
        self.idle_ticks = 0;
        self.swap_back = swap_back;
    }

    /// Forgets everything, and leaves the items where they are.
    pub fn reset(&mut self) {
        self.requested = None;
        self.anchor = None;
        self.planned = None;
        self.idle_ticks = 0;
    }

    fn next_swap(&self, event: &InventoryPlanEvent) -> Option<Swap> {
        let Some(slot) = self.requested else {
            return self.anchor.filter(|_| self.idle_ticks > self.swap_back);
        };
        let hotbar = match self.anchor {
            Some(anchor) => anchor.hotbar,
            None => {
                let empty = event.view.menu.find_empty(OWN_HOTBAR..OWN_HOTBAR + 9);
                empty.map_or(event.view.selected_slot, |slot| slot - OWN_HOTBAR)
            }
        };
        Some(Swap { slot, hotbar })
    }
}

#[handlers]
impl HotbarSwap {
    #[on(GameTickEvent)]
    fn count_idle_ticks(&mut self) {
        if self.requested.is_none() {
            self.idle_ticks = self.idle_ticks.saturating_add(1);
        }
    }

    #[on]
    fn plan(&mut self, event: &mut InventoryPlanEvent, cx: &mut Ctx<'_, Self>) {
        if !event.view.menu.is_own {
            return;
        }
        let Some(swap) = self.next_swap(event) else {
            return;
        };
        self.planned = Some((swap, self.requested.is_none()));
        let click = Click {
            container: None,
            slot: swap.slot,
            kind: ClickKind::Swap {
                hotbar: swap.hotbar,
            },
        };
        let chain = Chain {
            constraints: self.constraints.clone(),
            clicks: vec![click],
            priority: RequestPriority::NORMAL,
        };
        event.request(cx, chain);
    }

    #[on]
    fn swapped(&mut self, event: &ChainPerformedEvent, cx: &mut Ctx<'_, Self>) {
        if !event.is_for(cx) {
            return;
        }
        // The request may be gone already, but the item has to go back all the same.
        let Some((swap, puts_back)) = self.planned.take() else {
            return;
        };
        if puts_back {
            self.reset();
            return;
        }
        self.anchor.get_or_insert(swap);
        self.requested = None;
        self.idle_ticks = 0;
    }

    /// Those were other items.
    #[on(WorldChangeEvent)]
    fn world_changed(&mut self) {
        self.reset();
    }
}
