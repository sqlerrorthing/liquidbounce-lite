//! What the HUD shows; LiquidBounce's `HudComponentManager` and its theme's components.
//!
//! The [`Hud`](crate::modules::render::Hud) module has the [`Elements`] with their settings
//! and [`Placement`]s. The game describes itself in [`HudData`], and together they are a
//! [`HudState`]: all that is needed to draw the HUD, without the game.

mod data;
mod elements;
mod notifications;
mod placement;
mod rich_text;
mod tab_gui;

use module::{Bind, Category, ModuleManager};

pub use data::{Caption, Effect, HudData, HudPlayer, HudTarget, Key, OverlayMessage, Scoreboard};
pub use elements::{
    ArmorItems, ArrayList, CaptionDirection, ClosedCaptions, CraftingInventory, Direction, Effects,
    Element, ElementKind, Elements, EnderChestInventory, Hotbar, Image, Inventory,
    InventoryStatistics, KeyBinds, Keystrokes, Notifications as NotificationsElement, Order,
    Scoreboard as ScoreboardElement, ScoreboardPart, Shadow, Shown, Side, TabGui, TargetHud, Text,
    Watermark,
};
pub use notifications::{Notification, Notifications, Severity};
pub use placement::{Grab, HorizontalAnchor, Moved, OFFSET_LIMIT, Placement, Rect, VerticalAnchor};
pub use rich_text::{RichText, Span};
pub use tab_gui::TabGuiState;

use crate::modules::render::Hud;

/// Something only the game can draw, as it has the models and textures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// What is in a slot of the player's inventory, the hotbar first.
    Inventory(u8),
    /// The player's armor, from the head to the feet.
    Armor(u8),
    OffHand,
    /// The player's crafting grid.
    Crafting(u8),
    /// The ender chest as it was when the player looked into it last.
    EnderChest(u8),
    /// The target's armor, from the head to the feet.
    TargetArmor(u8),
    /// The face of the target, if it is a player.
    TargetFace,
    /// So many of an item.
    Item {
        id: String,
        count: u32,
    },
    /// The icon of a status effect.
    Effect(String),
}

/// A module, as far as the HUD is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudModule {
    pub name: &'static str,
    pub category: Category,
    pub enabled: bool,
    /// Whether it is left out of the array list.
    pub hidden: bool,
    pub tag: Option<String>,
    pub bind: Bind,
}

/// All that decides how the HUD looks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HudState {
    /// The size, 1 for a normal one.
    pub scale: f32,
    pub elements: Elements,
    pub modules: Vec<HudModule>,
    pub notifications: Vec<Notification>,
    pub tab_gui: TabGuiState,
    pub data: HudData,
}

impl HudState {
    /// `None` while the HUD is off.
    pub fn read(modules: &ModuleManager, data: HudData) -> Option<Self> {
        let hud = modules.get::<Hud>()?;
        if !hud.is_running() {
            return None;
        }
        let (scale, elements, tab_gui) = {
            let hud = hud.read()?;
            (hud.scale, hud.elements.clone(), hud.tab_gui().clone())
        };
        Some(Self {
            scale,
            elements,
            tab_gui,
            modules: modules
                .iter()
                .filter(|module| !module.info().not_activatable)
                .map(|module| HudModule {
                    name: module.name(),
                    category: module.info().category,
                    enabled: module.is_enabled(),
                    hidden: module.is_hidden(),
                    tag: module.tag(),
                    bind: module.bind(),
                })
                .collect(),
            notifications: modules.bus().shared::<Notifications>().current(),
            data,
        })
    }
}
