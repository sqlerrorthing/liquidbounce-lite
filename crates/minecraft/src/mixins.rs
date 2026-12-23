//! Patches of the game, grouped like the classes they go into: a mixin for
//! `net.minecraft.client.player.LocalPlayer` is in `client::player`. There is one file per
//! target class. The hooks are LiquidBounce's.

pub mod client;
pub mod network;
pub mod world;
