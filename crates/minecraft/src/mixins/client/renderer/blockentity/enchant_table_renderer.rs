use client::modules::render::DoRender;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::net::minecraft::client::model::Model;
use crate::net::minecraft::client::renderer::SubmitNodeCollector;
use crate::net::minecraft::client::renderer::blockentity::EnchantTableRenderer;
use crate::net::minecraft::client::resources::model::sprite::{SpriteGetter, SpriteId};

#[mixin(target = EnchantTableRenderer)]
pub struct EnchantTableRendererMixin;

#[mixin_impl]
impl EnchantTableRendererMixin {
    #[wrap_with_condition(
        method = "submit(Lnet/minecraft/client/renderer/blockentity/state/EnchantTableRenderState;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/state/level/CameraRenderState;)V",
        at = invoke("Lnet/minecraft/client/renderer/SubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;IIILnet/minecraft/client/resources/model/sprite/SpriteId;Lnet/minecraft/client/resources/model/sprite/SpriteGetter;I)V")
    )]
    #[allow(clippy::too_many_arguments)] // the game's
    fn show_book(
        _collector: SubmitNodeCollector,
        _model: Model,
        _state: JObject,
        _pose: PoseStack,
        _light: i32,
        _overlay: i32,
        _tint: i32,
        _texture: SpriteId,
        _sprites: SpriteGetter,
        _outline: i32,
    ) -> bool {
        !hides(DoRender::EnchantTableBook)
    }
}
