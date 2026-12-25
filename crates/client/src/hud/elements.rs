use std::path::PathBuf;

use configuration::{Color, Config, MultiChoice, Toggleable};

use super::Severity;
use super::placement::{HorizontalAnchor as X, Placement, VerticalAnchor as Y};

/// Declares the elements of the HUD: those there is one of, and those the user can add any
/// number of.
macro_rules! elements {
    (
        one { $(#[doc = $doc:literal] $field:ident: $kind:ident = $enabled:literal,)+ }
        many { $(#[doc = $many_doc:literal] $many:ident: $many_kind:ident,)+ }
    ) => {
        /// The elements of the HUD with their settings.
        #[derive(Config, Debug, Clone, PartialEq)]
        pub struct Elements {
            $(
                #[doc = $doc]
                #[config(default = Toggleable::new($enabled, $kind::default()))]
                pub $field: Toggleable<$kind>,
            )+
            $(#[doc = $many_doc] pub $many: Vec<$many_kind>,)+
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum ElementKind {
            $($kind,)+
            $($many_kind,)+
        }

        /// An element that shows.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum Element<'a> {
            $($kind(&'a $kind),)+
            $($many_kind(&'a $many_kind),)+
        }

        impl ElementKind {
            pub const ALL: &'static [Self] = &[$(Self::$kind,)+ $(Self::$many_kind,)+];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$kind => stringify!($kind),)+
                    $(Self::$many_kind => stringify!($many_kind),)+
                }
            }

            pub fn description(self) -> &'static str {
                match self {
                    $(Self::$kind => $doc.trim(),)+
                    $(Self::$many_kind => $many_doc.trim(),)+
                }
            }
        }

        impl Elements {
            /// Those that show, from the lowest to the topmost.
            pub fn shown(&self) -> Vec<Shown<'_>> {
                let mut shown = Vec::new();
                $(
                    if self.$field.enabled {
                        shown.push(Shown {
                            path: stringify!($field).to_owned(),
                            kind: ElementKind::$kind,
                            placement: self.$field.placement,
                            element: Element::$kind(&self.$field.inner),
                        });
                    }
                )+
                $(
                    for (index, element) in self.$many.iter().enumerate() {
                        shown.push(Shown {
                            path: format!("{}.{index}", stringify!($many)),
                            kind: ElementKind::$many_kind,
                            placement: element.placement,
                            element: Element::$many_kind(element),
                        });
                    }
                )+
                shown.sort_by_key(|shown| shown.placement.layer);
                shown
            }

            /// Whether another one of this kind can be shown.
            pub fn can_add(&self, kind: ElementKind) -> bool {
                match kind {
                    $(ElementKind::$kind => !self.$field.enabled,)+
                    $(ElementKind::$many_kind => true,)+
                }
            }

            /// Shows another element, over the others.
            pub fn add(&mut self, kind: ElementKind) {
                let layer = self.next_layer();
                match kind {
                    $(ElementKind::$kind => {
                        self.$field.enabled = true;
                        self.$field.placement.layer = layer;
                    })+
                    $(ElementKind::$many_kind => {
                        let mut element = $many_kind::default();
                        element.placement.layer = layer;
                        self.$many.push(element);
                    })+
                }
            }

            /// Takes away the element at a [path](Shown::path).
            pub fn remove(&mut self, path: &str) {
                $(if path == stringify!($field) {
                    self.$field.enabled = false;
                    return;
                })+
                let Some((list, index)) = split(path) else {
                    return;
                };
                $(if list == stringify!($many) && index < self.$many.len() {
                    self.$many.remove(index);
                })+
            }

            /// Gives the element at a [path](Shown::path) its first settings and place back.
            pub fn reset(&mut self, path: &str) {
                $(if path == stringify!($field) {
                    let layer = self.$field.placement.layer;
                    self.$field.inner = $kind::default();
                    self.$field.placement.layer = layer;
                    return;
                })+
                let Some((list, index)) = split(path) else {
                    return;
                };
                $(if list == stringify!($many)
                    && let Some(element) = self.$many.get_mut(index)
                {
                    let layer = element.placement.layer;
                    *element = $many_kind::default();
                    element.placement.layer = layer;
                })+
            }

            /// Where the element at a [path](Shown::path) is.
            pub fn placement_mut(&mut self, path: &str) -> Option<&mut Placement> {
                $(if path == stringify!($field) {
                    return Some(&mut self.$field.placement);
                })+
                let (list, index) = split(path)?;
                $(if list == stringify!($many) {
                    return Some(&mut self.$many.get_mut(index)?.placement);
                })+
                None
            }
        }

        fn default_placement(kind: ElementKind) -> Placement {
            match kind {
                $(ElementKind::$kind => $kind::default().placement,)+
                $(ElementKind::$many_kind => $many_kind::default().placement,)+
            }
        }
    };
}

fn split(path: &str) -> Option<(&str, usize)> {
    let (list, index) = path.split_once('.')?;
    Some((list, index.parse().ok()?))
}

elements! {
    one {
        /// The name of the client.
        watermark: Watermark = true,
        /// The modules by category, to be toggled with the arrow keys and Enter.
        tab_gui: TabGui = false,
        /// The enabled modules.
        array_list: ArrayList = true,
        /// The modules that were toggled, and other news.
        notifications: Notifications = true,
        /// A hotbar with health, food, armor and experience in place of the game's.
        hotbar: Hotbar = false,
        /// The server's scoreboard.
        scoreboard: Scoreboard = true,
        /// The armor you wear.
        armor_items: ArmorItems = false,
        /// How many you have of some items.
        inventory_statistics: InventoryStatistics = false,
        /// What is in your inventory.
        inventory: Inventory = false,
        /// What is in your crafting grid.
        crafting_inventory: CraftingInventory = false,
        /// What was in your ender chest when you opened it last.
        ender_chest_inventory: EnderChestInventory = false,
        /// Who you fight.
        target_hud: TargetHud = true,
        /// The effects you have.
        effects: Effects = true,
        /// The movement keys you press.
        keystrokes: Keystrokes = false,
        /// The modules with a key.
        key_binds: KeyBinds = true,
        /// The game's subtitles for sounds. They have to be on in its accessibility settings.
        closed_captions: ClosedCaptions = false,
    }
    many {
        /// A text of your own. Values go in braces, like {fps}, {ping} or {position.x}.
        texts: Text,
        /// A picture from a file.
        images: Image,
    }
}

/// An element that shows, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown<'a> {
    /// The path of its settings within the [`Elements`].
    pub path: String,
    pub kind: ElementKind,
    pub placement: Placement,
    pub element: Element<'a>,
}

impl ElementKind {
    /// Where it is until it is moved.
    pub fn placement(self) -> Placement {
        default_placement(self)
    }
}

impl Elements {
    /// The layer over all others.
    pub fn next_layer(&self) -> u32 {
        let top = self.shown().iter().map(|shown| shown.placement.layer).max();
        top.map_or(0, |top| top.saturating_add(1))
    }
}

/// An element that has nothing to set but its place.
macro_rules! plain {
    ($($(#[$attribute:meta])* $name:ident: $placement:expr;)+) => {$(
        $(#[$attribute])*
        #[derive(Config, Debug, Clone, PartialEq)]
        pub struct $name {
            #[config(default = $placement)]
            pub placement: Placement,
        }
    )+};
}

plain! {
    Watermark: Placement::new(X::Left, 15, Y::Top, 15);
    TabGui: Placement::new(X::Left, 15, Y::Top, 90);
    Hotbar: Placement::new(X::CenterTranslated, 0, Y::Bottom, 15);
    Inventory: Placement::new(X::Right, 35, Y::Bottom, 35);
    CraftingInventory: Placement::new(X::Right, 35, Y::Bottom, 305);
    EnderChestInventory: Placement::new(X::Right, 35, Y::Bottom, 170);
    TargetHud: Placement::new(X::Center, 20, Y::CenterTranslated, 0);
    Effects: Placement::new(X::Right, 15, Y::Bottom, 15);
    Keystrokes: Placement::new(X::Left, 15, Y::Bottom, 15);
    KeyBinds: Placement::new(X::Left, 15, Y::Top, 90);
    ClosedCaptions: Placement::new(X::Right, 2, Y::Bottom, 40);
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The longest at the bottom.
    Ascending,
    /// The longest at the top.
    Descending,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct ArrayList {
    #[config(default = Placement::new(X::Right, 0, Y::Top, 0))]
    pub placement: Placement,
    /// The mode of a module next to its name.
    #[config(default = true)]
    pub show_tags: bool,
    #[config(default = Side::Right)]
    pub item_alignment: Side,
    #[config(default = Order::Descending)]
    pub order: Order,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Notifications {
    #[config(default = Placement::new(X::Right, 15, Y::Bottom, 5))]
    pub placement: Placement,
    #[config(default = [
        Severity::Info,
        Severity::Success,
        Severity::Error,
        Severity::Enabled,
        Severity::Disabled,
    ].into_iter().collect(), not_empty)]
    pub severities: MultiChoice<Severity>,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreboardPart {
    Header,
    Name,
    Score,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Scoreboard {
    #[config(default = Placement::new(X::Left, 15, Y::CenterTranslated, 0))]
    pub placement: Placement,
    #[config(default = [
        ScoreboardPart::Header,
        ScoreboardPart::Name,
        ScoreboardPart::Score,
    ].into_iter().collect(), not_empty)]
    pub show: MultiChoice<ScoreboardPart>,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Vertical,
    Horizontal,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct ArmorItems {
    #[config(default = Placement::new(X::CenterTranslated, 240, Y::Bottom, 15))]
    pub placement: Placement,
    #[config(default = Direction::Vertical)]
    pub layout: Direction,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct InventoryStatistics {
    #[config(default = Placement::new(X::CenterTranslated, 220, Y::Bottom, 15))]
    pub placement: Placement,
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

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionDirection {
    Left,
    Right,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Shadow {
    #[config(range = -10..=10, default = 1, suffix = "px")]
    pub offset_x: i32,
    #[config(range = -10..=10, default = 1, suffix = "px")]
    pub offset_y: i32,
    #[config(default = Color::rgb(0, 0, 0))]
    pub color: Color,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Text {
    #[config(default = Placement::new(X::CenterTranslated, 0, Y::CenterTranslated, 0))]
    pub placement: Placement,
    /// Values go in braces: {fps}, {ping}, {speed}, {name}, {health}, {food}, {armor},
    /// {level}, {yaw}, {pitch}, {dimension}, {position.x}, {block_position.x}, ...
    #[config(default = "Text".to_owned())]
    pub text: String,
    #[config(default = Color::rgb(255, 255, 255))]
    pub color: Color,
    #[config(range = 1..=100, default = 14, suffix = "px")]
    pub size: u32,
    pub bold: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub shadow: Toggleable<Shadow>,
}

#[derive(Config, Debug, Clone, PartialEq)]
pub struct Image {
    #[config(default = Placement::new(X::CenterTranslated, 0, Y::CenterTranslated, 0))]
    pub placement: Placement,
    /// The path of a PNG, JPEG, WebP, GIF or SVG.
    pub file: String,
    #[config(range = 0.05..=10.0, step = 0.05, default = 1.0, suffix = "x")]
    pub scale: f32,
    #[config(range = 0..=100, default = 100, suffix = "%")]
    pub opacity: u32,
}

impl Image {
    /// `None` until one is chosen.
    pub fn path(&self) -> Option<PathBuf> {
        let path = self.file.trim().trim_matches('"');
        (!path.is_empty()).then(|| path.into())
    }
}
