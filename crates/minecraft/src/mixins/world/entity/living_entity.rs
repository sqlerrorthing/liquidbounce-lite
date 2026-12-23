use std::cell::Cell;

use client::Client;
use client::event::PlayerJumpEvent;
use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::net::minecraft::core::component::{DataComponentHolder, DataComponents};
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::phys::Vec3;
use crate::player::{corrected, is_local_player, local_player, player_state, view_vector};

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
        // The server knows where a player with this rotation is boosted to.
        let rotation = Client::get().rotations().corrected();
        JUMP_YAW.set(Some(rotation.map_or(event.yaw, |rotation| rotation.yaw)));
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

    #[modify_expression_value(
        method = "updateFallFlyingMovement",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getXRot()F")
    )]
    fn glide_pitch(&self, env: &mut Env, original: f32) -> Result<f32> {
        Ok(corrected(env, self)?.map_or(original, |rotation| rotation.pitch))
    }

    #[modify_expression_value(
        method = "updateFallFlyingMovement",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getLookAngle()Lnet/minecraft/world/phys/Vec3;")
    )]
    fn glide<'env>(&self, env: &mut Env<'env>, original: Vec3<'env>) -> Result<Vec3<'env>> {
        match corrected(env, self)? {
            Some(rotation) => view_vector(env, rotation),
            None => Ok(original),
        }
    }

    #[inject(method = "spawnItemParticles", at = head, cancellable)]
    fn hide_eating(
        env: &mut Env,
        #[local(args_only)] stack: ItemStack,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if !hides(DoRender::EatParticles) {
            return Ok(());
        }
        let food = DataComponents::food(env)?;
        if env
            .cast_local::<DataComponentHolder>(stack)?
            .has(env, &food)?
        {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
