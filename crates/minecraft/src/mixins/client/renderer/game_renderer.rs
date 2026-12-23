use patchit::Result;
use patchit::prelude::*;

use crate::camera;
use crate::net::minecraft::client::CameraType;
use crate::net::minecraft::client::renderer::GameRenderer;

#[mixin(target = GameRenderer)]
pub struct GameRendererMixin;

#[mixin_impl]
impl GameRendererMixin {
    #[modify_expression_value(
        method = "extractOptions",
        at = invoke("Lnet/minecraft/client/Options;getCameraType()Lnet/minecraft/client/CameraType;")
    )]
    fn perspective<'env>(
        env: &mut Env<'env>,
        original: CameraType<'env>,
    ) -> Result<CameraType<'env>> {
        camera::perspective(env, original)
    }
}
