use client::Client;
use client::modules::movement::{Ignore, Sprint};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::world::entity::player::Player;
use crate::player::is_local_player;

#[mixin(target = Player)]
pub struct PlayerMixin;

#[mixin_impl]
impl PlayerMixin {
    /// Blindness restricts sprinting.
    #[modify_return_value(method = "isMobilityRestricted")]
    fn ignore_blindness(&self, env: &mut Env, original: bool) -> Result<bool> {
        Ok(original
            && !(Client::get()
                .modules()
                .is_running_and(|sprint: &Sprint| sprint.ignores(Ignore::Blindness))
                && is_local_player(env, self)?))
    }
}
