use client::Client;
use client::modules::render::AntiBlind;
use patchit::prelude::*;

use crate::net::minecraft::client::multiplayer::LevelLoadTracker;

#[mixin(target = LevelLoadTracker)]
pub struct LevelLoadTrackerMixin;

#[mixin_impl]
impl LevelLoadTrackerMixin {
    /// How long the loading screen of a new world stays when everything is there.
    #[modify_expression_value(
        method = "isLevelReady",
        at = field("Lnet/minecraft/client/multiplayer/LevelLoadTracker;closeDelayMs:J", get)
    )]
    fn close_delay(original: i64) -> i64 {
        if skips_loading() { 0 } else { original }
    }
}

pub(super) fn skips_loading() -> bool {
    Client::get()
        .modules()
        .is_running_and(|anti_blind: &AntiBlind| anti_blind.skip_terrain_loading)
}
