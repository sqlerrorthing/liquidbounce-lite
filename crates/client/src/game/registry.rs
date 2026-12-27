//! What the game calls things, and how it refers to them.

use std::fmt;

use smol_str::SmolStr;

use super::RawObject;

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

/// Something that the game has in a registry of its own.
pub trait RegistryEntry: From<Identifier> {
    fn id(&self) -> &Identifier;
}
