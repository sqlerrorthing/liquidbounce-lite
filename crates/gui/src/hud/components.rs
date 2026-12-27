//! The components of the HUD, one file for each.

mod array_list;
mod closed_captions;
mod effects;
mod hotbar;
mod image;
mod items;
mod key_binds;
mod keystrokes;
pub(super) mod notifications;
mod scoreboard;
mod tab_gui;
mod target_hud;
mod text;
mod watermark;

pub use array_list::{ArrayList, Order, Side};
pub use closed_captions::ClosedCaptions;
pub use effects::Effects;
pub use hotbar::Hotbar;
pub use image::Image;
pub use items::{
    ArmorItems, CraftingInventory, Direction, EnderChestInventory, Inventory, InventoryStatistics,
};
pub use key_binds::KeyBinds;
pub use keystrokes::Keystrokes;
pub use notifications::Notifications;
pub use scoreboard::{Scoreboard, ScoreboardPart};
pub use tab_gui::TabGui;
pub use target_hud::TargetHud;
pub use text::{Shadow, Text};
pub use watermark::Watermark;

pub use super::tint::{Tint, TintSource};

const HEALTH: u32 = 0x00E0_4B56;
const ARMOR: u32 = 0x0048_90E8;

/// Without decimals that say nothing.
fn short(value: f32) -> String {
    let value = (value * 10.0).round() / 10.0;
    value.to_string()
}
