use client::Client;
use client::event::GameTickEvent;
use client::world::{player_view, simulation};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::item::component::AttackRange;
use crate::net::minecraft::world::phys::{HitResult, HitResult_Type, Vec3};
use crate::player::{local_player, movement_keys, update_rotation};
use crate::{actions, auto_blocking, camera, click_gui, inventory, packets, reach, status};

#[mixin(target = Minecraft)]
pub struct MinecraftMixin;

#[mixin_impl]
impl MinecraftMixin {
    /// Every frame, before the game handles input and draws.
    #[inject(method = "runTick", at = head)]
    fn sync_click_gui(&self, env: &mut Env) -> Result<()> {
        click_gui::with(|overlay| overlay.sync(env, self))
    }

    #[inject(method = "runTick", at = head)]
    fn send_packets(&self, env: &mut Env) -> Result<()> {
        packets::update(env, self)
    }

    /// The delays of clicks end between ticks too.
    #[inject(method = "runTick", at = head)]
    fn click(&self, env: &mut Env) -> Result<()> {
        if let Some(player) = local_player(env)?
            && !self.is_paused(env)?
        {
            inventory::update(env, self, &player)?;
        }
        Ok(())
    }

    #[inject(method = "tick", at = head)]
    fn tick(&self, env: &mut Env) -> Result<()> {
        simulation::forget();
        Client::get().start_tick();
        update_rotation(env, self)?;
        let player = local_player(env)?;
        let view = match &player {
            Some(player) => Some(player_view(env, player)?),
            None => None,
        };
        let options = self.options(env)?;
        let keys = movement_keys(env, &options)?;
        Client::get()
            .bus()
            .post(GameTickEvent { player: view, keys });
        // The game, and with it the player, stands still while it is paused.
        if let Some(player) = player
            && !self.is_paused(env)?
        {
            status::update_player(env, self, &player, keys)?;
            status::update_equipment(env, self, &player)?;
            actions::run(env, self, &player)?;
            inventory::update(env, self, &player)?;
        }
        click_gui::with(|overlay| overlay.tick_hud(env, self))
    }

    /// Screens of the game keep the player from hitting something. Modules may do so while the
    /// `ClickGUI` is open.
    #[wrap_with_condition(
        method = "tick",
        at = field("Lnet/minecraft/client/Minecraft;missTime:I", put, ordinal = 0)
    )]
    fn blocks_hits(_minecraft: Minecraft, _ticks: i32) -> bool {
        !click_gui::is_shown()
    }

    /// Asked before each tick of a frame.
    #[modify_expression_value(method = "runTick", at = invoke("Ljava/lang/Math;min(II)I"))]
    fn frame_ticks(ticks: i32, #[local(name = "i")] index: i32) -> i32 {
        Client::get().timer().frame_ticks(ticks, index)
    }

    /// The game would stop using the item, as the user does not hold the key down.
    #[modify_expression_value(
        method = "handleKeybinds",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;isUsingItem()Z", ordinal = 0)
    )]
    fn is_using_item(original: bool) -> bool {
        original && !auto_blocking::is_blocking()
    }

    /// Modules may need the hands for something else.
    #[inject(method = "startAttack", at = head, cancellable)]
    fn pause_attacks(&self, env: &mut Env, ci: &CallbackInfoReturnable<bool>) -> Result<()> {
        if !Client::get().combat().is_paused() {
            return Ok(());
        }
        let hit = self.hit_result(env)?;
        if hit.is_null() {
            return Ok(());
        }
        let (kind, miss) = (hit.get_type(env)?, HitResult_Type::miss(env)?);
        if !env.is_same_object(&kind, &miss)? {
            ci.set_return_value(env, false)?;
        }
        Ok(())
    }

    /// Weapons with a range of their own have to reach further too.
    #[modify_receiver(
        method = "startAttack",
        at = invoke("Lnet/minecraft/world/item/component/AttackRange;isInRange(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/phys/Vec3;)Z")
    )]
    fn attack_range<'env>(
        env: &mut Env<'env>,
        range: AttackRange<'env>,
        _attacker: LivingEntity<'env>,
        _at: Vec3<'env>,
    ) -> Result<AttackRange<'env>> {
        reach::attack_range(env, range)
    }

    #[inject(
        method = "updateLevelInEngines(Lnet/minecraft/client/multiplayer/ClientLevel;Z)V",
        at = head
    )]
    fn change_world(level: ClientLevel, _stop_sound: bool) {
        simulation::forget();
        Client::get().change_world();
        if level.is_null() {
            Client::get().disconnect();
            packets::forget_held();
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
