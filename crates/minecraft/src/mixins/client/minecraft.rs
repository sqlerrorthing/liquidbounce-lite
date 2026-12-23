use client::Client;
use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::player::update_rotation;

#[mixin(target = Minecraft)]
pub struct MinecraftMixin;

#[mixin_impl]
impl MinecraftMixin {
    /// Every frame, before the game handles input and draws.
    #[inject(method = "runTick", at = head)]
    fn sync_click_gui(&self, env: &mut Env) -> Result<()> {
        click_gui::with(|overlay| overlay.sync(env, self))
    }

    #[inject(method = "tick", at = head)]
    fn tick(&self, env: &mut Env) -> Result<()> {
        update_rotation(env, self)
    }

    #[inject(
        method = "updateLevelInEngines(Lnet/minecraft/client/multiplayer/ClientLevel;Z)V",
        at = head
    )]
    fn change_world(_level: ClientLevel, _stop_sound: bool) {
        Client::get().rotations().reset();
    }
}
