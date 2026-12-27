//! The packets between the game and the server. Modules see them, may change, cancel and
//! hold them back, and send their own.

mod class;
mod codec;
// The bindings return some classes as they are, and some as plain objects.
#[allow(clippy::useless_conversion)]
mod generated;

use std::sync::{Mutex, MutexGuard, PoisonError};

use client::Client;
use client::blink::BlinkAction;
use client::event::PacketEvent;
use client::packet::{Network, TransferOrigin};
use patchit::jni::JavaVM;
use patchit::jni::objects::{JIterator, JObject};
use patchit::jni::refs::Global;
use patchit::{Env, Error, Result};

use crate::inventory;
use crate::java::{JavaArrayList, JavaIterable};
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::network::Connection;
use crate::net::minecraft::network::protocol::game::ClientboundBundlePacket;
use crate::net::minecraft::network::protocol::{BundlePacket, Packet, PacketFlow};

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

/// Called before the game sends a packet, which modules may change. Returns whether to send
/// it now.
pub fn sending<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    packet: &mut Packet<'local>,
) -> Result<bool> {
    // The server of a singleplayer world has connections too.
    if !is_to_server(env, connection)? {
        return Ok(true);
    }
    let read = class::read(env, packet)?;
    let Some(read) = post(env, connection, TransferOrigin::Outgoing, packet, read)? else {
        return Ok(false);
    };
    if !inventory::sending(env, packet)? {
        return Ok(false);
    }
    let client = Client::get();
    client.packet_sent(&read);
    let may_wait = may_wait(&read);
    match client.blink(Some(read)) {
        BlinkAction::Flush => send_held(env)?,
        BlinkAction::Hold if may_wait => {
            let waiting = Held {
                connection: env.new_global_ref(connection)?,
                packet: env.new_global_ref(&*packet)?,
            };
            held().push(waiting);
            return Ok(false);
        }
        BlinkAction::Hold | BlinkAction::Pass => {}
    }
    Ok(true)
}

/// Called before the game handles a packet, which modules may change. Returns whether to do
/// so.
pub fn receiving<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    packet: &mut Packet<'local>,
) -> Result<bool> {
    if !Client::get().bus().has_hooks::<PacketEvent>() || !is_to_server(env, connection)? {
        return Ok(true);
    }
    match env.as_cast::<ClientboundBundlePacket>(&*packet) {
        Ok(_) => receiving_bundle(env, connection, packet).map(|()| true),
        Err(_) => receiving_one(env, connection, packet),
    }
}

fn receiving_one<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    packet: &mut Packet<'local>,
) -> Result<bool> {
    let read = class::read(env, packet)?;
    Ok(post(env, connection, TransferOrigin::Incoming, packet, read)?.is_some())
}

/// Several packets that the game handles at once. Modules get them one by one.
fn receiving_bundle<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    bundle: &mut Packet<'local>,
) -> Result<()> {
    let packets = env.as_cast::<BundlePacket>(&*bundle)?.sub_packets(env)?;
    let packets = env.cast_local::<JavaIterable>(packets)?.iterator(env)?;
    let packets = env.cast_local::<JIterator>(packets)?;
    let kept = JavaArrayList::new(env)?;
    let mut is_changed = false;
    // `None` at the end.
    while let Some(changed) = env.with_local_frame(8, |env| {
        let Some(packet) = packets.next(env)? else {
            return Ok::<_, Error>(None);
        };
        let original = env.cast_local::<Packet>(packet)?;
        let mut packet = env.new_local_ref(&original)?;
        if !receiving_one(env, connection, &mut packet)? {
            return Ok(Some(true));
        }
        kept.add(env, &packet)?;
        Ok(Some(!env.is_same_object(&packet, &original)?))
    })? {
        is_changed |= changed;
    }
    if is_changed {
        *bundle = ClientboundBundlePacket::new(env, &kept)?.into();
    }
    Ok(())
}

/// Lets modules see a packet, and puts the one they want in its place. `None` if they
/// cancelled it.
fn post<'local>(
    env: &mut Env<'local>,
    connection: &Connection,
    origin: TransferOrigin,
    packet: &mut Packet<'local>,
    read: client::packet::Packet,
) -> Result<Option<client::packet::Packet>> {
    let bus = Client::get().bus();
    if !bus.has_hooks::<PacketEvent>() {
        return Ok(Some(read));
    }
    let event = bus.post(PacketEvent {
        origin,
        packet: read.clone(),
        cancelled: false,
    });
    if event.cancelled {
        return Ok(None);
    }
    if event.packet != read {
        match class::write(env, connection, &event.packet) {
            Ok(changed) => *packet = changed,
            Err(error) => {
                eprintln!("[liquidbounce] cannot change a packet: {error}");
                return Ok(Some(read));
            }
        }
    }
    Ok(Some(event.packet))
}

fn is_to_server(env: &mut Env, connection: &Connection) -> Result<bool> {
    let (receiver, server) = (connection.get_sending(env)?, PacketFlow::serverbound(env)?);
    Ok(env.is_same_object(&receiver, &server)?)
}

/// Neither chat nor the start of a connection is held back.
fn may_wait(packet: &client::packet::Packet) -> bool {
    !matches!(
        packet.name(),
        "ClientIntentionPacket"
            | "ServerboundStatusRequestPacket"
            | "ServerboundPingRequestPacket"
            | "ServerboundChatPacket"
            | "ServerboundChatCommandPacket"
            | "ServerboundChatCommandSignedPacket"
    )
}

/// Sends the packets of modules.
#[derive(Debug)]
pub struct GameNetwork;

impl Network for GameNetwork {
    fn send(&self, packet: client::packet::Packet) {
        send(&packet, |env, connection, packet| {
            Ok(connection.send_packet(env, packet)?)
        });
    }

    fn send_silently(&self, packet: client::packet::Packet) {
        send(&packet, |env, connection, java| {
            // The inventory has to know of it, but has no say in it.
            inventory::sending(env, java)?;
            Client::get().packet_sent(&packet);
            // Only the shorter `send` has our hook.
            connection.send_packet_channel_future_listener(env, java, JObject::null())?;
            Ok(())
        });
    }
}

fn send(
    packet: &client::packet::Packet,
    send: impl FnOnce(&mut Env, &Connection, &Packet) -> Result<()>,
) {
    let sent = JavaVM::singleton().map_err(Error::from).and_then(|vm| {
        vm.attach_current_thread(|env| {
            env.with_local_frame(32, |env| {
                let listener = Minecraft::get_instance(env)?.get_connection(env)?;
                if listener.is_null() {
                    return Ok(());
                }
                let connection = listener.get_connection(env)?;
                let packet = class::write(env, &connection, packet)?;
                send(env, &connection, &packet)
            })
        })
    });
    if let Err(error) = sent {
        eprintln!("[liquidbounce] cannot send a {}: {error}", packet.name());
    }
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
