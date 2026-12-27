use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::network::Connection;
use crate::net::minecraft::network::protocol::Packet;
use crate::packets;

#[mixin(target = Connection)]
pub struct ConnectionMixin;

#[mixin_impl]
impl ConnectionMixin {
    #[inject(
        method = "send(Lnet/minecraft/network/protocol/Packet;)V",
        at = head,
        cancellable
    )]
    fn send(
        &self,
        env: &mut Env,
        #[local(args_only)] packet: &mut Packet,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if !packets::sending(env, self, packet)? {
            ci.cancel(env)?;
        }
        Ok(())
    }

    /// On the thread of the network, which only hands most packets over to the game's.
    #[inject(
        method = "channelRead0(Lio/netty/channel/ChannelHandlerContext;Lnet/minecraft/network/protocol/Packet;)V",
        at = invoke("Lnet/minecraft/network/PacketListener;shouldHandleMessage(Lnet/minecraft/network/protocol/Packet;)Z"),
        cancellable
    )]
    fn receive(
        &self,
        env: &mut Env,
        #[local(args_only)] packet: &mut Packet,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if !packets::receiving(env, self, packet)? {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
