use client::modules::render::DoRender;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::{cancel_if_hidden, hides};
use crate::java::JavaList;
use crate::net::minecraft::client::renderer::MapRenderer;

#[mixin(target = MapRenderer)]
pub struct MapRendererMixin;

#[mixin_impl]
impl MapRendererMixin {
    #[inject(method = "render", at = head, cancellable)]
    fn hide_contents(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        cancel_if_hidden(env, ci, DoRender::MapContents)
    }

    #[modify_expression_value(
        method = "render",
        at = field("Lnet/minecraft/client/renderer/state/MapRenderState;decorations:Ljava/util/List;", get)
    )]
    fn markers<'env>(env: &mut Env<'env>, original: JavaList<'env>) -> Result<JavaList<'env>> {
        if hides(DoRender::MapMarkers) {
            Ok(JavaList::of(env)?)
        } else {
            Ok(original)
        }
    }
}
