use client::Client;
use client::event::{HealthUpdateEvent, PlayerTeleportEvent};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::multiplayer::ClientPacketListener;
use crate::net::minecraft::network::protocol::game::{
    ClientboundPlayerPositionPacket, ClientboundSetHealthPacket,
};

#[mixin(target = ClientPacketListener)]
pub struct ClientPacketListenerMixin {
    /// The health in the last packet. The player may have the new one before the packet
    /// that sets it, as it is part of the entity's data too.
    #[unique(default = f32::NAN)]
    last_health: f32,
}

/// Both methods start on the network's thread, which only hands them over to the game's:
/// the hooks are after that.
#[mixin_impl]
impl ClientPacketListenerMixin {
    #[inject(
        method = "handleSetHealth",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;hurtTo(F)V")
    )]
    fn health(&self, env: &mut Env, packet: ClientboundSetHealthPacket) -> Result<()> {
        let health = packet.get_health(env)?;
        let last_health = self.last_health(env)?;
        self.set_last_health(env, health)?;
        let previous_health = if last_health.is_nan() {
            health
        } else {
            last_health
        };
        Client::get().bus().post(HealthUpdateEvent {
            health,
            previous_health,
        });
        Ok(())
    }

    #[inject(
        method = "handleMovePlayer",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn teleport(_packet: ClientboundPlayerPositionPacket) {
        Client::get().bus().post(PlayerTeleportEvent);
    }
}
