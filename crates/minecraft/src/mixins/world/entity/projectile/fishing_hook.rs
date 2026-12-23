use client::modules::movement::PushBy;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::entity::projectile::FishingHook;
use crate::player::{is_local_player, prevents_push};

#[mixin(target = FishingHook)]
pub struct FishingHookMixin;

#[mixin_impl]
impl FishingHookMixin {
    #[wrap_with_condition(
        method = "handleEntityEvent",
        at = invoke("Lnet/minecraft/world/entity/projectile/FishingHook;pullEntity(Lnet/minecraft/world/entity/Entity;)V")
    )]
    fn pull(env: &mut Env, _hook: FishingHook, entity: Entity) -> Result<bool> {
        Ok(!prevents_push(PushBy::FishingRod) || !is_local_player(env, &entity)?)
    }
}
