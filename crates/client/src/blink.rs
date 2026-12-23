//! Holding packets back, so that the server learns later what the player did; LiquidBounce's
//! `BlinkManager`.
//!
//! The game keeps the packets, in the order in which they were to be sent. Modules decide
//! what becomes of them in their handlers of a [`BlinkEvent`].

use events::Event;

use crate::Client;
use crate::event::PacketKind;

/// What to do with a packet. If handlers want different things, the last of these wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum BlinkAction {
    /// Sends everything that was held back, then this packet.
    #[default]
    Flush,
    /// Sends this packet, ahead of what was held back.
    Pass,
    /// Holds this packet back too.
    Hold,
}

/// Asks what to do with a packet before the game sends it, and once per frame whether to go
/// on holding back what is.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlinkEvent {
    /// `None` once per frame.
    pub packet: Option<PacketKind>,
    action: BlinkAction,
}

impl BlinkEvent {
    pub fn request(&mut self, action: BlinkAction) {
        self.action = self.action.max(action);
    }
}

impl Client {
    /// Called by the game with every packet it is about to send, and with `None` once per
    /// frame, when [`BlinkAction::Flush`] is what sends the packets that wait.
    pub fn blink(&self, packet: Option<PacketKind>) -> BlinkAction {
        let action = BlinkAction::default();
        self.bus().post(BlinkEvent { packet, action }).action
    }
}
