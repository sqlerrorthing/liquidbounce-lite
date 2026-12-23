use client::modules::movement::PushBy;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::phys::AABB;
use crate::player::prevents_push;

patchit::java_class! {
    JavaList => java.util.List,
    methods { static fn of() -> JavaList },
}

#[mixin(target = ClientLevel)]
pub struct ClientLevelMixin;

#[mixin_impl]
impl ClientLevelMixin {
    /// The client only moves its own player: these are the ones it is in the way of.
    #[inject(method = "getPushableEntities", at = head, cancellable)]
    fn pushable_entities<'env>(
        env: &mut Env<'env>,
        _pusher: Entity<'env>,
        _bounds: AABB<'env>,
        ci: &CallbackInfoReturnable<'env, JavaList<'env>>,
    ) -> Result<()> {
        if prevents_push(PushBy::Entities) {
            let none = JavaList::of(env)?;
            ci.set_return_value(env, none)?;
        }
        Ok(())
    }
}
