use std::cell::Cell;
use std::time::Instant;

use client::event::{HealthUpdateEvent, PlayerTeleportEvent, ServerSlotEvent};
use client::inventory::InventoryPacket;
use client::world::player_view;
use client::{Client, Rotation};
use patchit::Result;
use patchit::prelude::*;

use crate::java::JavaList;
use crate::net::minecraft::client::multiplayer::ClientPacketListener;
use crate::net::minecraft::network::protocol::game::{
    ClientboundContainerClosePacket, ClientboundContainerSetContentPacket,
    ClientboundContainerSetSlotPacket, ClientboundOpenScreenPacket,
    ClientboundPlayerPositionPacket, ClientboundPlayerRotationPacket, ClientboundRespawnPacket,
    ClientboundSetCursorItemPacket, ClientboundSetHealthPacket, ClientboundSetHeldSlotPacket,
    ClientboundSetTimePacket,
};
use crate::net::minecraft::world::level::Level;
use crate::player::{keep_camera, local_player};
use crate::{actions, inventory};

thread_local! {
    /// Where the camera looked before the packet that is being handled.
    static CAMERA: Cell<Option<Rotation>> = const { Cell::new(None) };
}

fn remember_camera(env: &mut Env) -> Result<()> {
    CAMERA.set(match local_player(env)? {
        Some(player) => Some(player_view(env, &player)?.rotation),
        None => None,
    });
    Ok(())
}

fn restore_camera(env: &mut Env) -> Result<()> {
    if let Some(camera) = CAMERA.take()
        && let Some(player) = local_player(env)?
    {
        keep_camera(env, &player, camera)?;
    }
    Ok(())
}

#[mixin(target = ClientPacketListener)]
pub struct ClientPacketListenerMixin {
    /// The health in the last packet. The player may have the new one before the packet
    /// that sets it, as it is part of the entity's data too.
    #[unique(default = f32::NAN)]
    last_health: f32,
}

/// The methods start on the network's thread, which only hands them over to the game's:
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
        method = "handleSetTime",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn time(&self, env: &mut Env, _packet: ClientboundSetTimePacket) -> Result<()> {
        let level = self.get_level(env)?;
        let tick_rate = AsRef::<Level>::as_ref(&level)
            .tick_rate_manager(env)?
            .tickrate(env)?;
        let server = Client::get().server();
        server.time_updated(Instant::now(), f64::from(tick_rate));
        Ok(())
    }

    /// The server makes a new player, whose cooldown starts.
    #[inject(
        method = "handleRespawn",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn respawn(_packet: ClientboundRespawnPacket) {
        let client = Client::get();
        client.combat().restart_cooldown(&client.timer());
    }

    #[inject(
        method = "handleMovePlayer",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn teleport(_packet: ClientboundPlayerPositionPacket) {
        Client::get().bus().post(PlayerTeleportEvent);
    }

    /// Remembers the camera until the server's rotation is accepted. A teleport does not
    /// turn a player in a vehicle.
    #[inject(
        method = "handleMovePlayer",
        at = invoke("Lnet/minecraft/client/multiplayer/ClientPacketListener;setValuesFromPositionPacket(Lnet/minecraft/world/entity/PositionMoveRotation;Ljava/util/Set;Lnet/minecraft/world/entity/Entity;Z)Z")
    )]
    fn before_teleport(env: &mut Env, _packet: ClientboundPlayerPositionPacket) -> Result<()> {
        remember_camera(env)
    }

    #[inject(
        method = "handleRotatePlayer",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn before_rotation(env: &mut Env, _packet: ClientboundPlayerRotationPacket) -> Result<()> {
        remember_camera(env)
    }

    #[inject(method = "handleMovePlayer", at = return)]
    fn after_teleport(env: &mut Env, _packet: ClientboundPlayerPositionPacket) -> Result<()> {
        restore_camera(env)
    }

    #[inject(method = "handleRotatePlayer", at = return)]
    fn after_rotation(env: &mut Env, _packet: ClientboundPlayerRotationPacket) -> Result<()> {
        restore_camera(env)
    }

    #[inject(
        method = "handleSetHeldSlot",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after),
        cancellable
    )]
    fn select_slot(
        env: &mut Env,
        packet: ClientboundSetHeldSlotPacket,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        let slot = packet.slot(env)?;
        let event = Client::get().bus().post(ServerSlotEvent {
            slot,
            cancelled: false,
        });
        if event.cancelled {
            ci.cancel(env)?;
            if let Some(player) = local_player(env)? {
                actions::send_slot(env, &player)?;
            }
        }
        Ok(())
    }

    #[inject(
        method = "handleOpenScreen",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn container_opened(_packet: ClientboundOpenScreenPacket) {
        inventory::tell(InventoryPacket::Opened);
    }

    #[inject(
        method = "handleContainerClose",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn container_closed(_packet: ClientboundContainerClosePacket) {
        inventory::tell(InventoryPacket::Closed);
    }

    #[inject(
        method = "handleContainerContent",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn container_content(
        env: &mut Env,
        packet: ClientboundContainerSetContentPacket,
    ) -> Result<()> {
        let (menu, carried) = (packet.container_id(env)?, packet.carried_item(env)?);
        let items = packet.items(env)?;
        let items = env.cast_local::<JavaList>(items)?;
        inventory::received_content(env, menu, &items, &carried)
    }

    #[inject(
        method = "handleContainerSetSlot",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn container_slot(env: &mut Env, packet: ClientboundContainerSetSlotPacket) -> Result<()> {
        let (menu, slot) = (packet.get_container_id(env)?, packet.get_slot(env)?);
        let item = packet.get_item(env)?;
        inventory::received_slot(env, menu, slot, &item)
    }

    #[inject(
        method = "handleSetCursorItem",
        at = invoke("Lnet/minecraft/network/protocol/PacketUtils;ensureRunningOnSameThread(Lnet/minecraft/network/protocol/Packet;Lnet/minecraft/network/PacketListener;Lnet/minecraft/network/PacketProcessor;)V", shift = after)
    )]
    fn cursor_item(env: &mut Env, packet: ClientboundSetCursorItemPacket) -> Result<()> {
        let item = packet.contents(env)?;
        inventory::received_carried(env, &item)
    }
}
