use client::{Client, Rotation};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::network::Connection;
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::game::{
    ServerboundAcceptTeleportationPacket, ServerboundMovePlayerPacket, ServerboundUseItemPacket,
};
use crate::{inventory, packets};

#[mixin(target = Connection)]
pub struct ConnectionMixin;

#[mixin_impl]
impl ConnectionMixin {
    /// Remembers what the server knows about the rotation. It only has to look at what is
    /// sent: when the server turns the player, the game answers with one of these packets.
    #[inject(method = "send(Lnet/minecraft/network/protocol/Packet;)V", at = head)]
    fn track_rotation(env: &mut Env, packet: Packet) -> Result<()> {
        if let Some(rotation) = sent_rotation(env, &packet)? {
            Client::get().rotations().sent(rotation);
        }
        Ok(())
    }

    #[inject(
        method = "send(Lnet/minecraft/network/protocol/Packet;)V",
        at = head,
        cancellable
    )]
    fn track_inventory(env: &mut Env, packet: Packet, ci: &mut CallbackInfo) -> Result<()> {
        if !inventory::sending(env, &packet)? {
            ci.cancel(env)?;
        }
        Ok(())
    }

    /// Comes last, as the packet may be sent much later.
    #[inject(
        method = "send(Lnet/minecraft/network/protocol/Packet;)V",
        at = head,
        cancellable
    )]
    fn hold_back(&self, env: &mut Env, packet: Packet, ci: &mut CallbackInfo) -> Result<()> {
        if !packets::sending(env, self, &packet)? {
            ci.cancel(env)?;
        }
        Ok(())
    }
}

fn sent_rotation(env: &mut Env, packet: &Packet) -> Result<Option<Rotation>> {
    macro_rules! downcast {
        ($class:ty) => {{
            let packet = env.new_local_ref(packet)?;
            env.cast_local::<$class>(packet)
        }};
    }
    if let Ok(packet) = downcast!(ServerboundMovePlayerPacket) {
        if !packet.has_rot(env)? {
            return Ok(None);
        }
        let (yaw, pitch) = (packet.y_rot(env)?, packet.x_rot(env)?);
        return Ok(Some(Rotation::new(yaw, pitch)));
    }
    if let Ok(packet) = downcast!(ServerboundUseItemPacket) {
        let (yaw, pitch) = (packet.y_rot(env)?, packet.x_rot(env)?);
        return Ok(Some(Rotation::new(yaw, pitch)));
    }
    if let Ok(packet) = downcast!(ServerboundAcceptTeleportationPacket) {
        let (yaw, pitch) = (packet.y_rot(env)?, packet.x_rot(env)?);
        return Ok(Some(Rotation::new(yaw, pitch)));
    }
    Ok(None)
}
