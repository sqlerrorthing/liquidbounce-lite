use client::Client;
use patchit::prelude::*;

// By name: the bindings leave out lambdas, so a target with bindings has no such method.
#[mixin(target = "net/minecraft/client/multiplayer/MultiPlayerGameMode")]
pub struct MultiPlayerGameModeMixin;

/// The packet of an item used in the air has the rotation it is used with. A lambda makes
/// it.
#[mixin_impl]
impl MultiPlayerGameModeMixin {
    #[modify_expression_value(
        method = "lambda$useItem$0",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getYRot()F")
    )]
    fn use_yaw(original: f32) -> f32 {
        let rotation = Client::get().rotations().current();
        rotation.map_or(original, |rotation| rotation.yaw)
    }

    #[modify_expression_value(
        method = "lambda$useItem$0",
        at = invoke("Lnet/minecraft/world/entity/player/Player;getXRot()F")
    )]
    fn use_pitch(original: f32) -> f32 {
        let rotation = Client::get().rotations().current();
        rotation.map_or(original, |rotation| rotation.pitch)
    }
}
