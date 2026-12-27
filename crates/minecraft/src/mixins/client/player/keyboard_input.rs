use bindings::FromJava;
use client::event::{MovementInputEvent, SprintEvent, SprintSource};
use client::{Client, DirectionalInput, MovementKeys, PlayerState};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::player::KeyboardInput;
use crate::net::minecraft::world::entity::player::Input;
use crate::player::{correct_input, local_player, player_state};

#[mixin(target = KeyboardInput)]
pub struct KeyboardInputMixin;

#[mixin_impl]
impl KeyboardInputMixin {
    #[modify_expression_value(
        method = "tick",
        at = new("Lnet/minecraft/world/entity/player/Input;<init>(ZZZZZZZ)V")
    )]
    fn change_input(env: &mut Env, original: Input<'_>) -> Result<Input<'_>> {
        let player = match local_player(env)? {
            Some(player) => player_state(env, &player)?,
            None => PlayerState::default(),
        };
        let keys = MovementKeys {
            input: DirectionalInput::from_java(env, &original)?,
            jump: original.jump(env)?,
            sneak: original.shift(env)?,
        };
        let mut new_keys = Client::get().bus().post(MovementInputEvent { keys }).keys;
        new_keys.input = correct_input(env, new_keys.input)?;
        let sprint = original.sprint(env)?;
        let event = Client::get().bus().post(SprintEvent {
            player: PlayerState {
                // The player still has the input of the previous tick.
                input: new_keys.input,
                ..player
            },
            source: SprintSource::Input,
            sprint,
        });
        if event.sprint == sprint && new_keys == keys {
            return Ok(original);
        }
        let MovementKeys { input, jump, sneak } = new_keys;
        Ok(Input::new(
            env,
            input.forwards,
            input.backwards,
            input.left,
            input.right,
            jump,
            sneak,
            event.sprint,
        )?)
    }
}
