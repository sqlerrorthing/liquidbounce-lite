use client::Client;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::DeltaTracker;
use crate::net::minecraft::client::renderer::GameRenderer;
use crate::player::{local_player, turn_camera};

#[mixin(target = GameRenderer)]
pub struct GameRendererMixin;

#[mixin_impl]
impl GameRendererMixin {
    /// Turns the player with a rotation that changes the look, before the camera follows.
    #[inject(method = "update", at = head)]
    fn change_look(env: &mut Env, delta: DeltaTracker) -> Result<()> {
        let partial_ticks = delta.get_game_time_delta_partial_tick(env, false)?;
        let Some(rotation) = Client::get().rotations().camera(partial_ticks) else {
            return Ok(());
        };
        match local_player(env)? {
            Some(player) => turn_camera(env, &player, rotation),
            None => Ok(()),
        }
    }
}
