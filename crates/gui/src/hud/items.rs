//! The items of the player.

use std::ops::Range;

use client::hud::{ArmorItems, Direction, InventoryStatistics, Picture};
use gpui::{AnyElement, IntoElement, ParentElement, Styled, px};
use gpui_component::{h_flex, v_flex};

use super::{Drawing, card};

const ITEM: f32 = 32.0;
const GAP: f32 = 4.0;

impl Drawing<'_> {
    pub(super) fn armor_items(&self, settings: &ArmorItems) -> AnyElement {
        let items = (0..4).map(|slot| self.picture(Picture::Armor(slot), ITEM));
        match settings.layout {
            Direction::Vertical => v_flex(),
            Direction::Horizontal => h_flex(),
        }
        .gap(px(2.0))
        .children(items)
        .into_any_element()
    }

    /// Slots next to and below each other.
    pub(super) fn grid(
        &self,
        columns: usize,
        slots: Range<u8>,
        picture: fn(u8) -> Picture,
    ) -> AnyElement {
        let slots: Vec<_> = slots.collect();
        let rows = slots.chunks(columns).map(|row| {
            h_flex()
                .gap(px(GAP))
                .children(row.iter().map(|slot| self.picture(picture(*slot), ITEM)))
        });
        card()
            .p(px(6.0))
            .child(v_flex().gap(px(GAP)).children(rows))
            .into_any_element()
    }

    pub(super) fn inventory_statistics(
        &self,
        settings: &InventoryStatistics,
    ) -> Option<AnyElement> {
        let items: Vec<_> = settings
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
                let count = self.state.data.items.get(&id).copied().unwrap_or(0);
                Picture::Item { id, count }
            })
            .filter(|picture| {
                let is_empty = matches!(picture, Picture::Item { count: 0, .. });
                settings.show_empty || self.is_editing || !is_empty
            })
            .collect();
        if items.is_empty() {
            return None;
        }
        let columns = settings.row_length.max(1) as usize;
        let rows = items.chunks(columns).map(|row| {
            h_flex()
                .gap(px(2.0))
                .children(row.iter().map(|item| self.picture(item.clone(), ITEM)))
        });
        let content = v_flex().gap(px(2.0)).children(rows.collect::<Vec<_>>());
        Some(content.into_any_element())
    }
}
