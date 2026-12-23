use client::Client;
use client::event::StopBreakingEvent;
use patchit::Result;
use patchit::prelude::*;

use crate::breaking;
use crate::interaction::may_attack;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::core::BlockPos;
use crate::net::minecraft::world::entity::Entity;
use crate::player::{local_player, silent_slot, use_rotation};

// By name: the bindings leave out lambdas, so a target with bindings has no such method.
#[mixin(target = "net/minecraft/client/multiplayer/MultiPlayerGameMode")]
pub struct MultiPlayerGameModeMixin;

/// The packet of an item used in the air has the rotation it is used with. A lambda makes
/// it.
#[mixin_impl]
impl MultiPlayerGameModeMixin {
    /// The hotbar slot the server gets to know.
    #[modify_expression_value(
        method = "ensureHasSentCarriedItem",
        at = invoke("Lnet/minecraft/world/entity/player/Inventory;getSelectedSlot()I")
    )]
    fn sent_slot(original: i32) -> i32 {
        silent_slot().unwrap_or(original)
    }

    /// Every tick with the attack key down, before the server gets to know the slot.
    #[inject(method = "continueDestroyBlock", at = head)]
    fn break_block(env: &mut Env, #[local(args_only)] position: BlockPos) -> Result<()> {
        let minecraft = Minecraft::get_instance(env)?;
        match local_player(env)? {
            Some(player) => breaking::break_block(env, &minecraft, &player, &position),
            None => Ok(()),
        }
    }

    #[inject(method = "stopDestroyBlock", at = head)]
    fn stop_breaking() {
        Client::get().bus().post(StopBreakingEvent);
    }

    #[inject(method = "attack", at = head, cancellable)]
    fn attack(
        env: &mut Env,
        #[local(args_only)] target: Entity,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        if let Some(player) = local_player(env)?
            && !may_attack(env, &player, &target)?
        {
            ci.cancel(env)?;
        }
        Ok(())
    }

    #[modify_expression_value(
        method = "lambda$useItem$0",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getYRot()F")
    )]
    fn use_yaw(original: f32) -> f32 {
        use_rotation().map_or(original, |rotation| rotation.yaw)
    }

    #[modify_expression_value(
        method = "lambda$useItem$0",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getXRot()F")
    )]
    fn use_pitch(original: f32) -> f32 {
        use_rotation().map_or(original, |rotation| rotation.pitch)
    }
}
