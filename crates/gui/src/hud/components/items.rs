use std::ops::Range;

use client::hud::Picture;
use configuration::Config;
use gpui::{IntoElement, ParentElement, Styled, px};
use gpui_component::{h_flex, v_flex};

use crate::hud::{Component, HudContext, card, component};

const ITEM: f32 = 32.0;
const GAP: f32 = 4.0;

/// The armor you wear.
#[component(at(CenterTranslated = 240, Bottom = 15))]
pub struct ArmorItems {
    #[config(default = Direction::Vertical)]
    pub layout: Direction,
}

impl Component for ArmorItems {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let items = (0..4).map(|slot| cx.picture(Picture::Armor(slot), ITEM));
        let content = match self.layout {
            Direction::Vertical => v_flex(),
            Direction::Horizontal => h_flex(),
        }
        .gap(px(2.0))
        .children(items);
        Some(content)
    }
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Vertical,
    Horizontal,
}

/// What is in your inventory.
#[component(at(Right = 35, Bottom = 35))]
pub struct Inventory {}

impl Component for Inventory {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        Some(grid(cx, 9, 9..36, Picture::Inventory))
    }
}

/// What is in your crafting grid.
#[component(at(Right = 35, Bottom = 305))]
pub struct CraftingInventory {}

impl Component for CraftingInventory {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        Some(grid(cx, 2, 0..4, Picture::Crafting))
    }
}

/// What was in your ender chest when you opened it last.
#[component(at(Right = 35, Bottom = 170))]
pub struct EnderChestInventory {}

impl Component for EnderChestInventory {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        Some(grid(cx, 9, 0..27, Picture::EnderChest))
    }
}

/// Slots next to and below each other.
fn grid(
    cx: &HudContext<'_>,
    columns: usize,
    slots: Range<u8>,
    picture: fn(u8) -> Picture,
) -> impl IntoElement + use<> {
    let slots: Vec<_> = slots.collect();
    let rows = slots.chunks(columns).map(|row| {
        h_flex()
            .gap(px(GAP))
            .children(row.iter().map(|slot| cx.picture(picture(*slot), ITEM)))
    });
    card()
        .p(px(6.0))
        .child(v_flex().gap(px(GAP)).children(rows))
}

/// How many you have of some items.
#[component(at(CenterTranslated = 220, Bottom = 15))]
pub struct InventoryStatistics {
    /// Identifiers, like `diamond`.
    #[config(default = ["emerald", "diamond", "gold_ingot", "iron_ingot", "copper_ingot"]
        .map(str::to_owned).to_vec())]
    pub items: Vec<String>,
    /// Also the items you do not have.
    #[config(default = true)]
    pub show_empty: bool,
    #[config(range = 1..=9, default = 1)]
    pub row_length: u32,
}

impl Component for InventoryStatistics {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| {
                if item.contains(':') {
                    item.clone()
                } else {
                    format!("minecraft:{item}")
                }
            })
            .map(|id| {
                let count = cx.state.data.items.get(&id).copied().unwrap_or(0);
                Picture::Item { id, count }
            })
            .filter(|picture| {
                let is_empty = matches!(picture, Picture::Item { count: 0, .. });
                self.show_empty || cx.is_editing || !is_empty
            })
            .collect();
        if items.is_empty() {
            return None;
        }
        let columns = self.row_length.max(1) as usize;
        let rows = items.chunks(columns).map(|row| {
            h_flex()
                .gap(px(2.0))
                .children(row.iter().map(|item| cx.picture(item.clone(), ITEM)))
        });
        let content = v_flex().gap(px(2.0)).children(rows.collect::<Vec<_>>());
        Some(content)
    }
}
