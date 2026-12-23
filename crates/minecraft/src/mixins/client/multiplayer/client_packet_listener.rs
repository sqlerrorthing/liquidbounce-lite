use client::Client;
use client::event::{HealthUpdateEvent, PlayerTeleportEvent};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::multiplayer::ClientPacketListener;
use crate::net::minecraft::network::protocol::game::{
    ClientboundPlayerPositionPacket, ClientboundSetHealthPacket,
};
use crate::net::minecraft::world::entity::LivingEntity;
use crate::player::local_player;

#[mixin(target = ClientPacketListener)]
pub struct ClientPacketListenerMixin;

/// Both methods start on the network's thread, which only hands them over to the game's:
/// the hooks are after that.
#[mixin_impl]
impl ClientPacketListenerMixin {
    #[inject(
        method = "handleSetHealth",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;hurtTo(F)V")
    )]
    fn health(env: &mut Env, packet: ClientboundSetHealthPacket) -> Result<()> {
        let health = packet.get_health(env)?;
        let Some(player) = local_player(env)? else {
            return Ok(());
        };
        let previous_health = AsRef::<LivingEntity>::as_ref(&player).get_health(env)?;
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
