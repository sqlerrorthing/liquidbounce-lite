use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::Minecraft;

#[mixin(target = Minecraft)]
pub struct MinecraftMixin;

#[mixin_impl]
impl MinecraftMixin {
    /// Every frame, before the game handles input and draws.
    #[inject(method = "runTick", at = head)]
    fn sync_click_gui(&self, env: &mut Env) -> Result<()> {
        click_gui::with(|overlay| overlay.sync(env, self))
    }
}
