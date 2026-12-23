use client::Client;
use client::event::{GameTickEvent, WorldChangeEvent};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::phys::HitResult;
use crate::player::{local_player, movement_keys, player_view, update_rotation};
use crate::{camera, click_gui};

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
        update_rotation(env, self)?;
        let player = match local_player(env)? {
            Some(player) => Some(player_view(env, &player)?),
            None => None,
        };
        let options = self.options(env)?;
        let keys = movement_keys(env, &options)?;
        Client::get().bus().post(GameTickEvent { player, keys });
        Ok(())
    }

    #[inject(
        method = "updateLevelInEngines(Lnet/minecraft/client/multiplayer/ClientLevel;Z)V",
        at = head
    )]
    fn change_world(level: ClientLevel, _stop_sound: bool) {
        Client::get().rotations().reset();
        Client::get().bus().post(WorldChangeEvent);
        if level.is_null() {
            Client::get().modules().on_disconnect();
        }
    }

    /// What the player looks at, seen from the free camera.
    #[wrap_operation(
        method = "pick",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;raycastHitResult(FLnet/minecraft/world/entity/Entity;)Lnet/minecraft/world/phys/HitResult;")
    )]
    fn pick_from_camera<'env>(
        env: &mut Env<'env>,
        player: LocalPlayer<'env>,
        partial_ticks: f32,
        entity: Entity<'env>,
        original: Operation<'env, HitResult<'env>>,
    ) -> Result<HitResult<'env>> {
        let from = env.new_local_ref(&entity)?;
        camera::from_camera(env, &entity, |env| {
            Ok(original.call(env, (player, partial_ticks, from))?)
        })
    }
}
