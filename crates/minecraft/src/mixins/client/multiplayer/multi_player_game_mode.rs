use crate::player::{silent_slot, use_rotation};
use patchit::prelude::*;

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
