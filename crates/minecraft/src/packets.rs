//! What the game sends to the server. Modules get to know of it, and may hold it back.

use std::sync::{Mutex, MutexGuard, PoisonError};

use client::Client;
use client::blink::BlinkAction;
use client::event::{PacketEvent, PacketKind};
use patchit::jni::objects::JObject;
use patchit::jni::refs::Global;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::network::Connection;
use crate::net::minecraft::network::protocol::game::{
    ServerboundAttackPacket, ServerboundChatCommandPacket, ServerboundChatPacket,
    ServerboundPlayerActionPacket, ServerboundPlayerActionPacket_Action, ServerboundPunchPacket,
    ServerboundSetCarriedItemPacket, ServerboundUseItemPacket,
};
use crate::net::minecraft::network::protocol::handshake::ClientIntentionPacket;
use crate::net::minecraft::network::protocol::ping::ServerboundPingRequestPacket;
use crate::net::minecraft::network::protocol::status::ServerboundStatusRequestPacket;
use crate::net::minecraft::network::protocol::{Packet, PacketFlow};

/// A packet that waits, and the connection it is for.
struct Held {
    connection: Global<Connection<'static>>,
    packet: Global<Packet<'static>>,
}

/// In the order in which the game wanted to send them, which it also does on the threads of
/// the network.
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<Held>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

macro_rules! is_any {
    ($env:expr, $packet:expr, $($class:ty)|+) => {
        $($env.as_cast::<$class>($packet).is_ok())||+
    };
}

/// Called before the game sends a packet. Returns whether it should do so now.
pub fn sending(env: &mut Env, connection: &Connection, packet: &Packet) -> Result<bool> {
    // The server of a singleplayer world has connections too.
    let (receiver, server) = (connection.get_sending(env)?, PacketFlow::serverbound(env)?);
    if !env.is_same_object(&receiver, &server)? {
        return Ok(true);
    }
    let client = Client::get();
    let kind = kind(env, packet)?;
    client.bus().post(PacketEvent { packet: kind });
    if is_any!(
        env,
        packet,
        ServerboundAttackPacket | ServerboundPunchPacket | ServerboundSetCarriedItemPacket
    ) {
        client.combat().restart_cooldown(&client.timer());
    }
    match client.blink(Some(kind)) {
        BlinkAction::Flush => send_held(env)?,
        BlinkAction::Hold if may_wait(env, packet) => {
            let waiting = Held {
                connection: env.new_global_ref(connection)?,
                packet: env.new_global_ref(packet)?,
            };
            held().push(waiting);
            return Ok(false);
        }
        BlinkAction::Hold | BlinkAction::Pass => {}
    }
    Ok(true)
}

fn kind(env: &mut Env, packet: &Packet) -> Result<PacketKind> {
    if let Ok(packet) = env.as_cast::<ServerboundPlayerActionPacket>(packet) {
        let action = packet.get_action(env)?;
        let swap = ServerboundPlayerActionPacket_Action::swap_item_with_offhand(env)?;
        if env.is_same_object(&action, &swap)? {
            return Ok(PacketKind::SwapHands);
        }
    }
    Ok(if is_any!(env, packet, ServerboundUseItemPacket) {
        PacketKind::UseItem
    } else if is_any!(env, packet, ServerboundSetCarriedItemPacket) {
        PacketKind::SelectSlot
    } else {
        PacketKind::Other
    })
}

/// Neither chat nor the start of a connection is held back.
fn may_wait(env: &mut Env, packet: &Packet) -> bool {
    !is_any!(
        env,
        packet,
        ClientIntentionPacket
            | ServerboundStatusRequestPacket
            | ServerboundPingRequestPacket
            | ServerboundChatPacket
            | ServerboundChatCommandPacket
    )
}

/// Locks them until all are sent: what another thread sends comes after them.
fn send_held(env: &mut Env) -> Result<()> {
    for Held { connection, packet } in held().drain(..) {
        connection.send_packet_channel_future_listener(env, &packet, JObject::null())?;
    }
    Ok(())
}

/// Called every frame: packets wait no longer than modules want them to.
pub fn update(env: &mut Env, minecraft: &Minecraft) -> Result<()> {
    if !is_connected(env, minecraft)? {
        forget_held();
    } else if Client::get().blink(None) == BlinkAction::Flush {
        send_held(env)?;
    }
    Ok(())
}

fn is_connected(env: &mut Env, minecraft: &Minecraft) -> Result<bool> {
    let listener = minecraft.get_connection(env)?;
    if listener.is_null() {
        return Ok(false);
    }
    Ok(listener.get_connection(env)?.is_connected(env)?)
}

/// Called when the player leaves the server.
pub fn forget_held() {
    held().clear();
}
