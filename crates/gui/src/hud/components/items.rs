use std::ops::Range;

use client::hud::Picture;
use client::item::ArmorSlot;
use client::world::LocalPlayer;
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
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        let items = ArmorSlot::ALL.map(|slot| cx.picture(Picture::Armor(slot), ITEM));
        match self.layout {
            Direction::Vertical => v_flex(),
            Direction::Horizontal => h_flex(),
        }
        .gap(px(2.0))
        .children(items)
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
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        grid(cx, 9, 9..36, Picture::Inventory)
    }
}

/// What is in your crafting grid.
#[component(at(Right = 35, Bottom = 305))]
pub struct CraftingInventory {}

impl Component for CraftingInventory {
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        grid(cx, 2, 0..4, Picture::Crafting)
    }
}

/// What was in your ender chest when you opened it last.
#[component(at(Right = 35, Bottom = 170))]
pub struct EnderChestInventory {}

impl Component for EnderChestInventory {
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        grid(cx, 9, 0..27, Picture::EnderChest)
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
    /// Identifiers, and how many there are.
    type Data = Vec<(String, u32)>;

    fn read(&self) -> Option<Vec<(String, u32)>> {
        let items = LocalPlayer::get()?.items();
        let items: Vec<_> = items.iter().map(|it| (it.id(), it.count())).collect();
        let counts = self.identifiers().map(|id| {
            let same = items.iter().filter(|(other, _)| *other == id);
            let count = same.map(|(_, count)| count).sum();
            (id, count)
        });
        let counts: Vec<_> = counts
            .filter(|(_, count)| self.show_empty || *count > 0)
            .collect();
        (!counts.is_empty()).then_some(counts)
    }

    fn preview(&self) -> Option<Vec<(String, u32)>> {
        let counts: Vec<_> = self.identifiers().map(|id| (id, 1)).collect();
        (!counts.is_empty()).then_some(counts)
    }

    fn render(&self, items: &Vec<(String, u32)>, cx: &mut HudContext<'_>) -> impl IntoElement {
        let columns = self.row_length.max(1) as usize;
        let rows = items.chunks(columns).map(|row| {
            let row = row.iter().map(|(id, count)| {
                let (id, count) = (id.clone(), *count);
                cx.picture(Picture::Item { id, count }, ITEM)
            });
            h_flex().gap(px(2.0)).children(row)
        });
        v_flex().gap(px(2.0)).children(rows)
    }
}

impl InventoryStatistics {
    fn identifiers(&self) -> impl Iterator<Item = String> {
        self.items.iter().map(|item| match item.contains(':') {
            true => item.clone(),
            false => format!("minecraft:{item}"),
        })
    }
}
