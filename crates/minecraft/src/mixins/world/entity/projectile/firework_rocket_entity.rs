use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::projectile::FireworkRocketEntity;
use crate::net::minecraft::world::phys::Vec3;
use crate::player::{corrected, view_vector};

#[mixin(target = FireworkRocketEntity)]
pub struct FireworkRocketEntityMixin;

#[mixin_impl]
impl FireworkRocketEntityMixin {
    /// Where a rocket boosts an elytra to.
    #[modify_expression_value(
        method = "tick",
        at = invoke("Lnet/minecraft/world/entity/LivingEntity;getLookAngle()Lnet/minecraft/world/phys/Vec3;")
    )]
    fn boost<'env>(&self, env: &mut Env<'env>, original: Vec3<'env>) -> Result<Vec3<'env>> {
        let glider = self.attached_to_entity(env)?;
        match corrected(env, &glider)? {
            Some(rotation) => view_vector(env, rotation),
            None => Ok(original),
        }
    }
}
