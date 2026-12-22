use client::event::{SprintEvent, SprintSource};
use client::{Client, PlayerState};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::player::KeyboardInput;
use crate::net::minecraft::world::entity::player::Input;
use crate::player::{directional_input, local_player, player_state};

#[mixin(target = KeyboardInput)]
pub struct KeyboardInputMixin;

#[mixin_impl]
impl KeyboardInputMixin {
    #[modify_expression_value(
        method = "tick",
        at = new("Lnet/minecraft/world/entity/player/Input;<init>(ZZZZZZZ)V")
    )]
    fn sprint_key(env: &mut Env, original: Input<'_>) -> Result<Input<'_>> {
        let player = match local_player(env)? {
            Some(player) => player_state(env, &player)?,
            None => PlayerState::default(),
        };
        let sprint = original.sprint(env)?;
        let event = Client::get().bus().post(SprintEvent {
            player: PlayerState {
                // The player still has the input of the previous tick.
                input: directional_input(env, &original)?,
                ..player
            },
            source: SprintSource::Input,
            sprint,
        });
        if event.sprint == sprint {
            return Ok(original);
        }
        let (forward, backward) = (original.forward(env)?, original.backward(env)?);
        let (left, right) = (original.left(env)?, original.right(env)?);
        let (jump, shift) = (original.jump(env)?, original.shift(env)?);
        Ok(Input::new(
            env,
            forward,
            backward,
            left,
            right,
            jump,
            shift,
            event.sprint,
        )?)
    }
}
