use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::Entity;
use crate::player::corrected;

#[mixin(target = Entity)]
pub struct EntityMixin;

#[mixin_impl]
impl EntityMixin {
    /// The direction that the movement keys move the player to.
    #[modify_expression_value(
        method = "moveRelative",
        at = invoke("Lnet/minecraft/world/entity/Entity;getYRot()F")
    )]
    fn movement_yaw(&self, env: &mut Env, original: f32) -> Result<f32> {
        Ok(corrected(env, self)?.map_or(original, |rotation| rotation.yaw))
    }
}
