//! The things of the game as plain values: items, blocks, the data of entities, text and so on.
//!
//! Most of it is generated from the classes of the game, with their names and those of their
//! fields; `Outer$Inner` is `OuterInner`. Things that the game has in a registry have
//! constants, like [`Item::DIAMOND_SWORD`], but may be anything that a server comes up with.

mod block;
mod entity;
mod item;
mod player;
mod registry;
mod text;
mod util;

use std::time::SystemTime;

pub use fastnbt::Value as Nbt;
use uuid::Uuid;

pub use block::*;
pub use entity::*;
pub use item::*;
pub use player::*;
pub use registry::*;
pub use text::*;
pub use util::*;

use crate::{DVec3, Quat, Vec3};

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

include!(concat!(env!("OUT_DIR"), "/game.rs"));
