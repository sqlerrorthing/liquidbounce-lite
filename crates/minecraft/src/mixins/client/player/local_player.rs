use client::Client;
use client::event::{SprintEvent, SprintSource};
use client::modules::movement::{Ignore, Sprint};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::player::LocalPlayer;
use crate::player::player_state;

#[mixin(target = LocalPlayer)]
pub struct LocalPlayerMixin;

#[mixin_impl]
impl LocalPlayerMixin {
    #[modify_expression_value(
        method = "aiStep",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;canStartSprinting()Z")
    )]
    fn start_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::MovementTick, original)
    }

    #[modify_expression_value(
        method = "aiStep",
        at = invoke("Lnet/minecraft/world/entity/player/Input;sprint()Z")
    )]
    fn start_sprint_by_key(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::MovementTick, original)
    }

    #[modify_expression_value(
        method = "shouldStopRunSprinting",
        at = field("Lnet/minecraft/client/player/LocalPlayer;horizontalCollision:Z", get)
    )]
    fn ignore_collision(original: bool) -> bool {
        original
            && !Client::get()
                .modules()
                .is_running_and(|sprint: &Sprint| sprint.ignores(Ignore::Collision))
    }

    /// Stops a sprint that a handler of the event does not want.
    #[modify_return_value(method = "shouldStopRunSprinting")]
    fn stop_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        Ok(original || !post(env, self, SprintSource::MovementTick, true)?)
    }

    #[modify_expression_value(
        method = "sendIsSprintingIfNeeded",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;isSprinting()Z")
    )]
    fn network_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        post(env, self, SprintSource::Network, original)
    }
}

/// Emits a [`SprintEvent`] and returns what its handlers decided.
fn post(env: &mut Env, player: &LocalPlayer, source: SprintSource, sprint: bool) -> Result<bool> {
    let player = player_state(env, player)?;
    let event = Client::get().bus().post(SprintEvent {
        player,
        source,
        sprint,
    });
    Ok(event.sprint)
}
