//! What packets are made of: items, blocks, the data of entities, text and so on.
//!
//! Most of it is generated from the classes of the game, with their names and those of their
//! fields; `Outer$Inner` is `OuterInner`. Things that the game has in a registry have
//! constants, like [`Item::DIAMOND_SWORD`], but may be anything that a server comes up with.

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::SystemTime;

pub use fastnbt::Value as Nbt;
use smol_str::SmolStr;
use uuid::Uuid;

use crate::{DVec3, Quat, Rotation, Vec3};

/// An object of the game that has no class here. Only the game makes them.
#[derive(Clone)]
pub struct RawObject(Arc<dyn Any + Send + Sync>);

impl RawObject {
    /// Called by the game.
    pub fn new(object: impl Any + Send + Sync) -> Self {
        Self(Arc::new(object))
    }

    /// Called by the game, with the type it has given to [`new`](Self::new).
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

/// Whether it is the very same object.
impl PartialEq for RawObject {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for RawObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawObject")
    }
}

/// `minecraft:stone`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identifier(SmolStr);

impl Identifier {
    /// With the namespace.
    pub const fn new_static(id: &'static str) -> Self {
        Self(SmolStr::new_static(id))
    }

    /// Without a namespace, it is one of `minecraft`.
    pub fn new(id: impl AsRef<str>) -> Self {
        let id = id.as_ref();
        Self(match id.contains(':') {
            true => SmolStr::new(id),
            false => smol_str::format_smolstr!("minecraft:{id}"),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn namespace(&self) -> &str {
        self.0
            .split_once(':')
            .map_or("", |(namespace, _)| namespace)
    }

    pub fn path(&self) -> &str {
        self.0.split_once(':').map_or(&self.0, |(_, path)| path)
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Names something of a registry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceKey {
    pub registry: Identifier,
    pub id: Identifier,
}

impl ResourceKey {
    /// Both with the namespace.
    pub const fn new_static(registry: &'static str, id: &'static str) -> Self {
        Self {
            registry: Identifier::new_static(registry),
            id: Identifier::new_static(id),
        }
    }
}

/// Names several things of a registry at once.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TagKey {
    pub registry: Identifier,
    pub id: Identifier,
}

/// Something of a registry that depends on the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Holder<T = RawObject> {
    Reference(ResourceKey),
    /// Not in the registry, but described on the spot.
    Direct(Box<T>),
}

impl<T> Holder<T> {
    /// `None` for one that is not in the registry.
    pub fn key(&self) -> Option<&ResourceKey> {
        match self {
            Self::Reference(key) => Some(key),
            Self::Direct(_) => None,
        }
    }
}

/// Several things of a registry, in holders or by themselves.
#[derive(Debug, Clone, PartialEq)]
pub enum HolderSet<T> {
    Tag(TagKey),
    Direct(Vec<T>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}

/// Bits in groups of 64, the first one in the lowest bit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct BitSet(pub Vec<u64>);

impl BitSet {
    pub fn contains(&self, bit: usize) -> bool {
        let group = self.0.get(bit / 64);
        group.is_some_and(|group| group & (1 << (bit % 64)) != 0)
    }
}

/// An RSA key, encoded as X.509.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PublicKey(pub Vec<u8>);

/// Who a player is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameProfile {
    pub id: Uuid,
    pub name: String,
    pub properties: Vec<ProfileProperty>,
}

/// Like the textures of the skin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileProperty {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionAndRotation {
    pub position: DVec3,
    pub rotation: Rotation,
}

/// Where a click hits a block; the game's `BlockHitResult`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    pub block: [i32; 3],
    pub side: Direction,
    /// The point in the world.
    pub location: DVec3,
    /// Whether the player's head is in the block.
    pub inside: bool,
    /// Whether it is the world border instead of a block.
    pub world_border: bool,
}

/// Text, with what a click on it does and the like.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub contents: Box<ComponentContents>,
    /// `None` if it is plain.
    pub style: Option<Box<Style>>,
    /// Come after the contents, with the style unless they have another one.
    pub siblings: Vec<Component>,
}

impl Component {
    /// Text without a style.
    pub fn text(text: impl Into<String>) -> Self {
        let text = PlainTextContentsLiteralContents { text: text.into() };
        Self {
            contents: Box::new(ComponentContents::LiteralContents(text)),
            style: None,
            siblings: Vec::new(),
        }
    }
}

/// What is put into the gaps of a translation.
#[derive(Debug, Clone, PartialEq)]
pub enum TranslationArgument {
    Component(Component),
    String(String),
    /// A number.
    Other(RawObject),
}

/// How often the player has done something.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stat {
    pub kind: StatType,
    /// The block, item, entity, ... or the custom statistic.
    pub value: Identifier,
}

/// A block and its properties, like `facing`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockState {
    pub block: Block,
    /// All that the block has. Those that are left out get their default.
    pub properties: BTreeMap<SmolStr, SmolStr>,
}

impl BlockState {
    pub fn get(&self, property: &str) -> Option<&str> {
        self.properties.get(property).map(SmolStr::as_str)
    }
}

impl From<Block> for BlockState {
    /// The default state.
    fn from(block: Block) -> Self {
        Self {
            block,
            properties: BTreeMap::new(),
        }
    }
}

/// Items in a slot, in a hand or on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStack {
    pub item: Item,
    pub count: i32,
    /// What is different from the item itself.
    pub components: DataComponentPatch,
}

impl ItemStack {
    pub const EMPTY: Self = Self {
        item: Item::AIR,
        count: 0,
        components: DataComponentPatch {
            set: Vec::new(),
            removed: Vec::new(),
        },
    };

    pub fn new(item: Item, count: i32) -> Self {
        Self {
            item,
            count,
            ..Self::EMPTY
        }
    }

    pub fn is_empty(&self) -> bool {
        self.count <= 0 || self.item == Item::AIR
    }
}

/// Changes to the components that an item has by default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DataComponentPatch {
    pub set: Vec<DataComponent>,
    pub removed: Vec<DataComponentType>,
}

impl DataComponentPatch {
    /// The component of this type, if it is set.
    pub fn get(&self, component: &DataComponentType) -> Option<&DataComponent> {
        self.set.iter().find(|set| set.kind() == *component)
    }
}

/// A part of the data of an entity. The number depends on the class of the entity: each class
/// counts on from its super class.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityDataValue {
    pub id: i32,
    pub value: EntityData,
}

macro_rules! registry {
    ($(#[$doc:meta])* $name:ident { $($constant:ident = $id:literal,)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Identifier);

        impl $name {
            $(pub const $constant: Self = Self(Identifier::new_static($id));)*

            pub const fn new(id: Identifier) -> Self {
                Self(id)
            }
        }

        impl RegistryEntry for $name {
            fn id(&self) -> &Identifier {
                &self.0
            }
        }

        impl From<Identifier> for $name {
            fn from(id: Identifier) -> Self {
                Self(id)
            }
        }
    };
}

/// Something that the game has in a registry of its own.
pub trait RegistryEntry: From<Identifier> {
    fn id(&self) -> &Identifier;
}

macro_rules! components {
    ($($name:ident($type:ty) = $id:literal,)*) => {
        /// Something that an item has, like a name or damage.
        #[derive(Debug, Clone, PartialEq)]
        pub enum DataComponent {
            $($name($type),)*
            /// Of a type that is not modelled.
            Other(DataComponentType, RawObject),
        }

        impl DataComponent {
            pub fn kind(&self) -> DataComponentType {
                match self {
                    $(Self::$name(_) => DataComponentType(Identifier::new_static($id)),)*
                    Self::Other(kind, _) => kind.clone(),
                }
            }
        }
    };
}

include!(concat!(env!("OUT_DIR"), "/data.rs"));
