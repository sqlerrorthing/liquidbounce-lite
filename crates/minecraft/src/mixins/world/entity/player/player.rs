use client::Client;
use client::modules::combat::AutoWeapon;
use client::modules::movement::{Ignore, Sprint};
use client::world::{LocalPlayer, NO_COOLDOWN_SPEED};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::phys::Vec3;
use crate::player::{corrected, is_local_player, view_vector};
use crate::reach;

#[mixin(target = Player)]
pub struct PlayerMixin;

#[mixin_impl]
impl PlayerMixin {
    /// Blindness restricts sprinting.
    #[modify_return_value(method = "isMobilityRestricted")]
    fn ignore_blindness(&self, env: &mut Env, original: bool) -> Result<bool> {
        Ok(original
            && !(Client::get()
                .modules()
                .is_running_and(|sprint: &Sprint| sprint.ignores(Ignore::Blindness))
                && is_local_player(env, self)?))
    }

    #[modify_return_value(method = "entityInteractionRange")]
    fn entity_range(&self, env: &mut Env, original: f64) -> Result<f64> {
        Ok(match reach::entity_increase() {
            Some(increase) if is_local_player(env, self)? => original + f64::from(increase),
            _ => original,
        })
    }

    #[modify_return_value(method = "blockInteractionRange")]
    fn block_range(&self, env: &mut Env, original: f64) -> Result<f64> {
        Ok(match reach::block_increase() {
            Some(increase) if is_local_player(env, self)? => original + f64::from(increase),
            _ => original,
        })
    }

    /// The cooldown is the one of the weapon that the next hit is made with.
    #[modify_expression_value(
        method = "getCurrentItemAttackStrengthDelay",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getAttributeValue(Lnet/minecraft/core/Holder;)D")
    )]
    fn attack_speed(&self, env: &mut Env, original: f64) -> Result<f64> {
        let modules = Client::get().modules();
        if original >= NO_COOLDOWN_SPEED
            || !modules.is_running_and(|_: &AutoWeapon| true)
            || !is_local_player(env, self)?
        {
            return Ok(original);
        }
        let player = LocalPlayer::get();
        let mut speed = None;
        modules.is_running_and(|auto_weapon: &AutoWeapon| {
            speed = player.as_ref().and_then(|it| auto_weapon.attack_speed(it));
            true
        });
        Ok(speed.unwrap_or(original))
    }

    /// Where an attack pushes entities to.
    #[modify_expression_value(
        method = ["causeExtraKnockback", "doSweepAttack"],
        at = invoke("Lnet/minecraft/world/entity/player/Player;getYRot()F")
    )]
    fn knockback_yaw(&self, env: &mut Env, original: f32) -> Result<f32> {
        Ok(corrected(env, self)?.map_or(original, |rotation| rotation.yaw))
    }

    /// Whether to swim up or down.
    #[modify_expression_value(
        method = "travel",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getLookAngle()Lnet/minecraft/world/phys/Vec3;")
    )]
    fn swim<'env>(&self, env: &mut Env<'env>, original: Vec3<'env>) -> Result<Vec3<'env>> {
        match corrected(env, self)? {
            Some(rotation) => view_vector(env, rotation),
            None => Ok(original),
        }
    }
}
