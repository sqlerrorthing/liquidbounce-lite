use std::cell::Cell;

use client::Client;
use client::event::PlayerJumpEvent;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::player::{is_local_player, local_player, player_state};

thread_local! {
    /// The yaw of the local player's jump, from the event to the boost further down.
    static JUMP_YAW: Cell<Option<f32>> = const { Cell::new(None) };
}

#[mixin(target = LivingEntity)]
pub struct LivingEntityMixin;

#[mixin_impl]
impl LivingEntityMixin {
    /// Emits the jump event. `jumpFromGround` starts by reading the jump power and
    /// returns when it is zero, which is how a cancelled event stops the jump.
    #[modify_expression_value(
        method = "jumpFromGround",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getJumpPower()F")
    )]
    fn jump(&self, env: &mut Env, original: f32) -> Result<f32> {
        JUMP_YAW.set(None);
        if !is_local_player(env, self)? {
            return Ok(original);
        }
        let Some(player) = local_player(env)? else {
            return Ok(original);
        };
        let event = Client::get().bus().post(PlayerJumpEvent {
            player: player_state(env, &player)?,
            motion: original,
            yaw: AsRef::<Entity>::as_ref(&player).get_y_rot(env)?,
            cancelled: false,
        });
        if event.cancelled {
            return Ok(0.0);
        }
        JUMP_YAW.set(Some(event.yaw));
        Ok(event.motion)
    }

    /// The direction of the sprint boost.
    #[modify_expression_value(
        method = "jumpFromGround",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getYRot()F")
    )]
    fn jump_yaw(original: f32) -> f32 {
        JUMP_YAW.take().unwrap_or(original)
    }
}
