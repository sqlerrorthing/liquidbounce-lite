use configuration::{Config, Modes, Toggleable};
use events::Ctx;
use module::{Module, handlers, module};

use crate::action::{ActionCtx, PlayerAction};
use crate::combat::CombatManager;
use crate::event::{BlockBreakingEvent, InventoryEvent, StopBreakingEvent, WorldChangeEvent};
use crate::hotbar::SilentHotbar;
use crate::inventory::{HotbarSwap, InventoryConstraints};
use crate::item::Tool;
use crate::registry;

/// A tool with less durability is about to break.
const MIN_DURABILITY: u32 = 2;

/// What a list of blocks means.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Only these.
    Whitelist,
    /// All others.
    Blacklist,
}

/// Also takes tools from the inventory. They go back once you do not need them any more.
#[derive(Config, Debug)]
pub struct ConsiderInventory {
    pub constraints: InventoryConstraints,
    #[config(skip)]
    swap: HotbarSwap,
}

/// The fastest tool for the block.
#[derive(Config, Debug)]
pub struct DynamicTool {
    /// Also uses tools that are about to break.
    pub ignore_durability: bool,
    pub consider_inventory: Toggleable<ConsiderInventory>,
}

/// Always the same slot.
#[derive(Config, Debug)]
pub struct StaticTool {
    #[config(range = 0..=8)]
    pub slot: u32,
}

#[derive(Config, Debug)]
pub enum ToolSelector {
    Dynamic(DynamicTool),
    Static(StaticTool),
}

/// Breaks some blocks only with silk touch, or only without.
#[derive(Config, Debug)]
pub struct SilkTouchHandler {
    /// `Whitelist` needs silk touch for the blocks, `Blacklist` avoids it.
    #[config(default = Filter::Whitelist)]
    pub filter: Filter,
    #[config(default = default_silk_touch_blocks())]
    pub blocks: Vec<String>,
}

impl SilkTouchHandler {
    fn allows(&self, tool: &Tool, block: &str) -> bool {
        !registry::lists(&self.blocks, block)
            || (self.filter == Filter::Blacklist) == (tool.silk_touch == 0)
    }
}

/// Only works around a bed.
#[derive(Config, Debug)]
pub struct RequireNearBed {
    #[config(range = 3.0..=50.0, default = 10.0)]
    pub distance: f32,
}

/// Picks the best tool for the block you break.
#[module(category = World)]
#[derive(Debug)]
pub struct AutoTool {
    pub tool_selector: Modes<ToolSelector>,
    /// The blocks to pick a tool for, see `blocks`.
    #[config(default = Filter::Blacklist)]
    pub filter: Filter,
    /// Blocks by their name, like `stone`.
    pub blocks: Vec<String>,
    pub silk_touch_handler: Toggleable<SilkTouchHandler>,
    /// How long to keep the tool after breaking.
    #[config(range = 1..=100, default = 20, suffix = "ticks")]
    pub swap_back_delay: u32,
    /// How long to break a block before the tool changes.
    #[config(range = 0..=100, suffix = "ticks")]
    pub switch_delay: u32,
    pub require_sneaking: bool,
    pub not_during_combat: bool,
    pub require_near_bed: Toggleable<RequireNearBed>,
    /// The block that is being broken, and the player's age when that started.
    #[config(skip)]
    breaking: Option<([i32; 3], u32)>,
}

impl Module for AutoTool {
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        cx.bus().shared::<SilentHotbar>().release::<Self>();
        self.breaking = None;
        let left = self.inventory_mut().and_then(|it| it.swap.reset());
        if let Some(action) = left {
            cx.act(action);
        }
    }
}

#[handlers]
impl AutoTool {
    #[on]
    fn pick_tool(&mut self, event: &BlockBreakingEvent, cx: &mut Ctx<'_, Self>) {
        if self.switch_delay > 0 {
            // Only once for each block.
            let start = match self.breaking {
                Some((position, start)) if position == event.position => start,
                _ => event.age,
            };
            self.breaking = Some((event.position, start));
            if event.age.saturating_sub(start) < self.switch_delay {
                return;
            }
        }
        if self.is_prevented(event, cx) {
            self.clear_request();
            return;
        }
        let lists = registry::lists(&self.blocks, &event.block);
        if lists != (self.filter == Filter::Whitelist) {
            return;
        }
        if let Some(slot) = self.tool_slot(event) {
            let hotbar = cx.bus().shared::<SilentHotbar>();
            hotbar.select::<Self>(slot, self.swap_back_delay);
        }
    }

    #[on(StopBreakingEvent)]
    fn stop_breaking(&mut self) {
        self.clear_request();
    }

    #[on]
    fn swap_items(&mut self, event: &InventoryEvent, cx: &mut Ctx<'_, Self>) {
        let swap_back = self.swap_back_delay;
        let in_combat = cx.bus().shared::<CombatManager>().is_in_combat();
        if let Some(action) = self.swap_action(event, in_combat, swap_back) {
            cx.act(action);
        }
    }

    #[on(WorldChangeEvent)]
    fn world_changed(&mut self) {
        self.breaking = None;
        if let Some(inventory) = self.inventory_mut() {
            inventory.swap.reset();
        }
    }
}

impl AutoTool {
    /// How far to look for a bed.
    pub fn bed_range(&self) -> Option<f32> {
        let near_bed = &self.require_near_bed;
        near_bed.enabled.then_some(near_bed.distance)
    }

    fn is_prevented(&self, event: &BlockBreakingEvent, cx: &Ctx<'_, Self>) -> bool {
        self.not_during_combat && cx.bus().shared::<CombatManager>().is_in_combat()
            || self.require_sneaking && !event.sneaking
            || self.bed_range().is_some_and(|range| {
                let distance = event.bed_distance;
                distance.is_none_or(|distance| distance > range)
            })
    }

    /// The hotbar slot to use, if there is a good one. Else the item may be on its way from
    /// the inventory.
    fn tool_slot(&mut self, event: &BlockBreakingEvent) -> Option<usize> {
        let silk_touch = &self.silk_touch_handler;
        let allows = |tool: &Tool| !silk_touch.enabled || silk_touch.allows(tool, &event.block);
        match self.tool_selector.get_mut() {
            ToolSelector::Static(tool) => Some(tool.slot as usize),
            ToolSelector::Dynamic(mode) => {
                let durable = |tool: &Tool| {
                    mode.ignore_durability
                        || tool.max_damage == 0
                        || tool.durability > MIN_DURABILITY
                };
                let considered = &mut mode.consider_inventory;
                let slots = if considered.enabled {
                    &event.slots[..]
                } else {
                    &event.slots[..9]
                };
                let slot = best_tool(slots, event, |tool| durable(tool) && allows(tool));
                if !considered.enabled {
                    return slot;
                }
                match slot {
                    Some(slot) if slot >= 9 => {
                        considered.swap.request(slot);
                        None
                    }
                    Some(slot) => {
                        considered.swap.clear_request();
                        considered.swap.keep();
                        Some(slot)
                    }
                    None => {
                        considered.swap.clear_request();
                        None
                    }
                }
            }
        }
    }

    fn inventory_mut(&mut self) -> Option<&mut Toggleable<ConsiderInventory>> {
        // Items may still be on their way back after the mode has changed.
        match self.tool_selector.mode_mut(0)? {
            ToolSelector::Dynamic(mode) => Some(&mut mode.consider_inventory),
            ToolSelector::Static(_) => None,
        }
    }

    fn clear_request(&mut self) {
        if let Some(inventory) = self.inventory_mut() {
            inventory.swap.clear_request();
        }
    }

    fn swap_action(
        &mut self,
        event: &InventoryEvent,
        in_combat: bool,
        swap_back: u32,
    ) -> Option<PlayerAction> {
        let inventory = self.inventory_mut()?;
        let is_enabled = inventory.enabled;
        let ConsiderInventory { constraints, swap } = &mut **inventory;
        if is_enabled {
            swap.tick(event, in_combat, constraints, swap_back)
        } else {
            swap.reset()
        }
    }
}

/// The slot with the fastest tool, the nearest to the selected one if there are several.
fn best_tool(
    slots: &[Tool],
    event: &BlockBreakingEvent,
    filter: impl Fn(&Tool) -> bool,
) -> Option<usize> {
    if event.creative {
        return None;
    }
    let distance = |slot: usize| {
        // The hotbar is nearer than the rest of the inventory.
        if slot < 9 {
            slot.abs_diff(event.selected_slot)
        } else {
            usize::MAX
        }
    };
    let tools = slots.iter().enumerate().filter(|(_, tool)| filter(tool));
    tools
        .min_by(|(left_slot, left), (right_slot, right)| {
            let by_speed = right.speed().total_cmp(&left.speed());
            by_speed.then_with(|| distance(*left_slot).cmp(&distance(*right_slot)))
        })
        .map(|(slot, _)| slot)
}

fn default_silk_touch_blocks() -> Vec<String> {
    ["ender_chest", "glowstone", "sea_lantern", "turtle_egg"]
        .map(str::to_owned)
        .into()
}
