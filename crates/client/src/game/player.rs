use uuid::Uuid;

use super::{Identifier, StatType};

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

/// How often the player has done something.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stat {
    pub kind: StatType,
    /// The block, item, entity, ... or the custom statistic.
    pub value: Identifier,
}
