use patchit::prelude::*;

use super::level_load_tracker::skips_loading;

// By name: the class is private.
#[mixin(target = "net/minecraft/client/multiplayer/LevelLoadTracker$WaitingForPlayerChunk")]
pub struct WaitingForPlayerChunkMixin;

#[mixin_impl]
impl WaitingForPlayerChunkMixin {
    #[modify_return_value(method = "isReady")]
    fn skip_chunks(original: bool) -> bool {
        original || skips_loading()
    }
}
