use patchit::prelude::*;

use crate::camera;
use crate::net::minecraft::client::renderer::entity::LivingEntityRenderer;
use crate::net::minecraft::world::entity::Entity;

#[mixin(target = LivingEntityRenderer)]
pub struct LivingEntityRendererMixin;

#[mixin_impl]
impl LivingEntityRendererMixin {
    /// The game hides the name of the entity it looks from. The free camera sees it.
    #[modify_expression_value(
        method = "shouldShowName(Lnet/minecraft/world/entity/LivingEntity;D)Z",
        at = invoke("Lnet/minecraft/client/Minecraft;getCameraEntity()Lnet/minecraft/world/entity/Entity;")
    )]
    fn show_own_name(original: Entity<'_>) -> Entity<'_> {
        if camera::is_free() {
            Entity::null()
        } else {
            original
        }
    }
}
