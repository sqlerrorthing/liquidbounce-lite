//! What modules make the player do.
//!
//! Handlers cannot call into the game: this crate does not know it, and the module is
//! locked while they run. They [queue](ActionCtx::act) actions instead, which the game
//! carries out in order once the handlers of a [`PlayerUpdateEvent`] or an
//! [`EquipmentEvent`] are done.
//!
//! [`PlayerUpdateEvent`]: crate::event::PlayerUpdateEvent
//! [`EquipmentEvent`]: crate::event::EquipmentEvent

use std::sync::Arc;

use configuration::Config;
use module::events::Ctx;
use parking_lot::Mutex;

use crate::item::Hand;
use crate::{DVec3, Rotation};

/// The packets that tell the server about the player's movement.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovePacket {
    OnGroundOnly,
    PositionAndOnGround,
    LookAndOnGround,
    #[config(default)]
    Full,
}

/// How to block hits with an item. The game tells with a
/// [`BlockingEvent`](crate::event::BlockingEvent) if it worked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// The hand with the item.
    pub hand: Hand,
    /// Where to look for it.
    pub rotation: Rotation,
    /// Clicks on the entity or block that the player looks at first, like the game does.
    pub interact: Interact,
    /// Tries both hands, the main hand first, like the game does. Otherwise only `hand` is
    /// used.
    pub both_hands: bool,
}

/// What a click is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Interact {
    /// Nothing, whatever is there.
    Nothing,
    /// The block in this direction, if there is one.
    Block,
    /// An entity, by its id, at a point of its hitbox.
    Entity { id: i32, point: DVec3 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerAction {
    SetVelocity(DVec3),
    /// Sends the player's position or rotation again, `count` times.
    SendMovement {
        packet: MovePacket,
        count: u32,
    },
    /// Uses the item in a hand, like a click into the air.
    UseItem {
        hand: Hand,
        /// Where to look for it. `None` for where the player looks anyway.
        rotation: Option<Rotation>,
    },
    /// Stops using an item, without telling the server.
    ReleaseItem,
    /// Stops using an item, like when the user lets the key go.
    StopUsingItem,
    Block(Block),
    /// Attacks an entity, by its id, and swings.
    Attack {
        entity: i32,
        /// Goes on sprinting. Usually a hit slows the player down.
        keep_sprint: bool,
    },
    /// Swings at what the crosshair is on, a block or nothing: a hit that misses.
    Miss,
    /// Tells the server to look somewhere.
    SendRotation(Rotation),
    /// Tells the server that the inventory is closed, and nothing else.
    SendCloseInventory,
    /// Selects another hotbar slot and the old one again, only for the server.
    SwitchSlotAndBack,
    /// Exchanges the items in the hands and back again, only for the server.
    SwapHandsAndBack,
    /// Plays the sound of a button.
    PlayClick {
        volume: f32,
        pitch: f32,
    },
    /// Gives the player the night vision effect, or takes it away, without the server.
    SetNightVision(bool),
    /// Exchanges the items in the two hands, as a click in the inventory.
    SwapHands,
}

/// The actions that wait for the game.
///
/// A handle: clones are the same queue. Every [`Client`](crate::Client) has
/// [one](crate::Client::actions), and handlers reach it with [`ActionCtx`].
#[derive(Debug, Clone, Default)]
pub struct PlayerActions(Arc<Mutex<Vec<PlayerAction>>>);

impl PlayerActions {
    pub fn push(&self, action: PlayerAction) {
        self.0.lock().push(action);
    }

    /// Called by the game, which carries them out.
    pub fn take(&self) -> Vec<PlayerAction> {
        std::mem::take(&mut self.0.lock())
    }
}

/// Acts for the player from a handler.
pub trait ActionCtx {
    fn act(&self, action: PlayerAction);
}

impl<T: 'static> ActionCtx for Ctx<'_, T> {
    fn act(&self, action: PlayerAction) {
        self.bus().shared::<PlayerActions>().push(action);
    }
}
