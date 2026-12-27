//! The packets the game and the server send each other, as classes of their own.
//!
//! Handlers of a [`PacketEvent`](crate::event::PacketEvent) read, change and cancel them, and
//! any handler sends its own with [`PacketCtx`]:
//!
//! ```
//! use client::event::PacketEvent;
//! use client::packet::{
//!     ClientboundSetEntityMotionPacket, PacketCtx, ServerboundMovePlayerPacket,
//!     ServerboundSetCarriedItemPacket,
//! };
//! use module::events::{Cancellable, Ctx};
//! use module::{Module, handlers, module};
//!
//! #[module(category = Player)]
//! #[derive(Debug)]
//! struct Example {}
//!
//! impl Module for Example {}
//!
//! #[handlers]
//! impl Example {
//!     #[on]
//!     fn packet(&mut self, event: &mut PacketEvent, cx: &mut Ctx<'_, Self>) {
//!         if let Some(packet) = event.packet.get_mut::<ServerboundMovePlayerPacket>() {
//!             packet.on_ground = true;
//!         }
//!         if event.packet.is::<ClientboundSetEntityMotionPacket>() {
//!             event.cancel();
//!             // Other handlers of the event see this one,
//!             cx.send_packet(ServerboundSetCarriedItemPacket { slot: 3 });
//!             // but not this one.
//!             cx.send_packet_silently(ServerboundSetCarriedItemPacket { slot: 4 });
//!         }
//!     }
//! }
//! ```
//!
//! They have the names the game gives them. Those without a class here are an
//! [`OtherPacket`], which can still be cancelled, kept, and sent later.

mod clientbound;
mod serverbound;
mod value;

use std::any::Any;
use std::fmt;
use std::sync::{Arc, OnceLock};

use events::Ctx;

pub use clientbound::*;
pub use serverbound::*;
pub use value::*;

use crate::{Client, Rotation};

/// Who sends a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferOrigin {
    /// The server.
    Incoming,
    /// The game, or a module.
    Outgoing,
}

/// The game's own packet, or the parts of it that have no classes here. Only the game makes
/// them.
#[derive(Clone)]
pub struct RawPacket(Arc<dyn Any + Send + Sync>);

impl RawPacket {
    /// Called by the game.
    pub fn new(packet: impl Any + Send + Sync) -> Self {
        Self(Arc::new(packet))
    }

    /// Called by the game, with the type it has given to [`new`](Self::new).
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl PartialEq for RawPacket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for RawPacket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawPacket")
    }
}

/// A packet that has no class here.
#[derive(Debug, Clone, PartialEq)]
pub struct OtherPacket {
    /// The name of its class in the game, like `ClientboundLoginPacket`.
    pub name: String,
    pub raw: RawPacket,
}

/// One of the classes of packets.
pub trait PacketClass: Into<Packet> {
    fn of(packet: &Packet) -> Option<&Self>;

    fn of_mut(packet: &mut Packet) -> Option<&mut Self>;
}

macro_rules! packets {
    ($($class:ident,)*) => {
        /// Any packet.
        #[derive(Debug, Clone, PartialEq)]
        pub enum Packet {
            $($class($class),)*
            Other(OtherPacket),
        }

        impl Packet {
            /// The name of its class in the game.
            pub fn name(&self) -> &str {
                match self {
                    $(Self::$class(_) => stringify!($class),)*
                    Self::Other(packet) => &packet.name,
                }
            }
        }

        $(
            impl From<$class> for Packet {
                fn from(packet: $class) -> Self {
                    Self::$class(packet)
                }
            }

            impl PacketClass for $class {
                fn of(packet: &Packet) -> Option<&Self> {
                    match packet {
                        Packet::$class(packet) => Some(packet),
                        _ => None,
                    }
                }

                fn of_mut(packet: &mut Packet) -> Option<&mut Self> {
                    match packet {
                        Packet::$class(packet) => Some(packet),
                        _ => None,
                    }
                }
            }
        )*
    };
}

packets! {
    ClientboundAnimatePacket,
    ClientboundBlockChangedAckPacket,
    ClientboundBlockDestructionPacket,
    ClientboundContainerClosePacket,
    ClientboundContainerSetDataPacket,
    ClientboundDamageEventPacket,
    ClientboundEntityEventPacket,
    ClientboundExplodePacket,
    ClientboundHurtAnimationPacket,
    ClientboundKeepAlivePacket,
    ClientboundLevelEventPacket,
    ClientboundMoveVehiclePacket,
    ClientboundPingPacket,
    ClientboundPlayerAbilitiesPacket,
    ClientboundPlayerPositionPacket,
    ClientboundPlayerRotationPacket,
    ClientboundRemoveEntitiesPacket,
    ClientboundSetEntityMotionPacket,
    ClientboundSetExperiencePacket,
    ClientboundSetHealthPacket,
    ClientboundSetHeldSlotPacket,
    ClientboundSetTimePacket,
    ClientboundTakeItemEntityPacket,
    ClientboundTeleportEntityPacket,
    ClientboundTickingStatePacket,
    ServerboundAcceptTeleportationPacket,
    ServerboundAttackPacket,
    ServerboundChatCommandPacket,
    ServerboundChatPacket,
    ServerboundClientCommandPacket,
    ServerboundClientTickEndPacket,
    ServerboundCommandSuggestionPacket,
    ServerboundContainerButtonClickPacket,
    ServerboundContainerClosePacket,
    ServerboundContainerSlotStateChangedPacket,
    ServerboundInteractPacket,
    ServerboundKeepAlivePacket,
    ServerboundMovePlayerPacket,
    ServerboundMoveVehiclePacket,
    ServerboundPaddleBoatPacket,
    ServerboundPickItemFromBlockPacket,
    ServerboundPickItemFromEntityPacket,
    ServerboundPlayerAbilitiesPacket,
    ServerboundPlayerActionPacket,
    ServerboundPlayerCommandPacket,
    ServerboundPlayerInputPacket,
    ServerboundPlayerLoadedPacket,
    ServerboundPongPacket,
    ServerboundPunchPacket,
    ServerboundRenameItemPacket,
    ServerboundSelectBundleItemPacket,
    ServerboundSelectTradePacket,
    ServerboundSetCarriedItemPacket,
    ServerboundUseItemOnPacket,
    ServerboundUseItemPacket,
}

impl Packet {
    pub fn is<P: PacketClass>(&self) -> bool {
        self.get::<P>().is_some()
    }

    /// The packet, if it is a `P`.
    pub fn get<P: PacketClass>(&self) -> Option<&P> {
        P::of(self)
    }

    pub fn get_mut<P: PacketClass>(&mut self) -> Option<&mut P> {
        P::of_mut(self)
    }

    /// Where the player looks from now on, for the server.
    fn sent_rotation(&self) -> Option<Rotation> {
        match self {
            Self::ServerboundMovePlayerPacket(packet) => packet.rotation,
            Self::ServerboundUseItemPacket(packet) => Some(Rotation::new(packet.yaw, packet.pitch)),
            // When the server turns the player, the game answers with it.
            Self::ServerboundAcceptTeleportationPacket(packet) => {
                Some(Rotation::new(packet.yaw, packet.pitch))
            }
            _ => None,
        }
    }

    fn restarts_cooldown(&self) -> bool {
        matches!(
            self,
            Self::ServerboundAttackPacket(_)
                | Self::ServerboundPunchPacket(_)
                | Self::ServerboundSetCarriedItemPacket(_)
        )
    }
}

impl Client {
    /// Called once by the game, which sends the packets of modules.
    pub fn set_network(&self, network: impl Network + 'static) {
        self.bus().shared::<NetworkAccess>().set(network);
    }

    /// Called by the game with every packet that the server gets, silent ones too: remembers
    /// what the server makes of it.
    pub fn packet_sent(&self, packet: &Packet) {
        if let Some(rotation) = packet.sent_rotation() {
            self.rotations().sent(rotation);
        }
        if packet.restarts_cooldown() {
            self.combat().restart_cooldown(&self.timer());
        }
    }
}

/// Sends packets to the server the player is on, if there is one.
pub trait Network: fmt::Debug + Send + Sync {
    /// Sends it like the game does, with a [`PacketEvent`](crate::event::PacketEvent).
    fn send(&self, packet: Packet);

    /// Sends it without any event.
    fn send_silently(&self, packet: Packet);
}

/// The [`Network`] of the game.
///
/// A handle: clones are the same. Handlers use [`PacketCtx`].
#[derive(Debug, Clone, Default)]
pub struct NetworkAccess(Arc<OnceLock<Box<dyn Network>>>);

impl NetworkAccess {
    fn set(&self, network: impl Network + 'static) {
        assert!(self.0.set(Box::new(network)).is_ok(), "the network is set");
    }
}

impl Network for NetworkAccess {
    fn send(&self, packet: Packet) {
        if let Some(network) = self.0.get() {
            network.send(packet);
        }
    }

    fn send_silently(&self, packet: Packet) {
        if let Some(network) = self.0.get() {
            network.send_silently(packet);
        }
    }
}

/// Sends packets from a handler.
///
/// They are sent in order, as soon as the handler returns. That is before the
/// [actions](crate::action) it asks for, which wait for the game. Outside of a world,
/// nothing is sent.
pub trait PacketCtx {
    /// Sends a packet like the game does: handlers of a
    /// [`PacketEvent`](crate::event::PacketEvent) see it, this module's too, and may change
    /// or cancel it, and it may be [held back](crate::blink).
    fn send_packet(&self, packet: impl Into<Packet>);

    /// Sends a packet without any event, ahead of the packets that are held back.
    fn send_packet_silently(&self, packet: impl Into<Packet>);
}

impl<T: 'static> PacketCtx for Ctx<'_, T> {
    fn send_packet(&self, packet: impl Into<Packet>) {
        let (network, packet) = (self.bus().shared::<NetworkAccess>(), packet.into());
        // Its event needs the module, which is locked while the handler runs.
        self.defer(move || network.send(packet));
    }

    fn send_packet_silently(&self, packet: impl Into<Packet>) {
        let (network, packet) = (self.bus().shared::<NetworkAccess>(), packet.into());
        // Not now either, to stay in order.
        self.defer(move || network.send_silently(packet));
    }
}
