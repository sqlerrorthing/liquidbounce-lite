//! [`KillAura`] and its settings.

mod auto_blocking;
mod clicker;
mod fail_swing;
mod fight_bot;
mod range_indicator;
mod scene;

use std::ops::RangeInclusive;
use std::time::Duration;

use configuration::{Config, MultiChoice, Toggleable};
use module::events::Ctx;
use module::{Module, ModuleCtx, handlers, module};

use crate::action::{ActionCtx, Interact, PlayerAction};
use crate::combat::{CombatManager, CriticalHits};
use crate::event::{
    AttackKeyEvent, GameTickEvent, MovementInputEvent, OverlayRenderEvent, PlayerUpdateEvent,
    RotationUpdateEvent, SprintEvent, SprintSource, WorldRenderEvent,
};
use crate::input::InputTracker;
use crate::math::{random, wrap_degrees};
use crate::rotation::{
    AimBox, CombatRotationConfig, PointTracker, Reachable, RequestPriority, RotationCtx,
    RotationManager, look_at_box,
};
use crate::target::{TargetCategory, TargetRenderer, TargetSelector, distance_squared};
use crate::world::{
    AttackRange, Entity, EntityHit, LocalPlayer, Shapes, WeaponKind, World, WorldCtx,
    entity_in_crosshair,
};
use crate::{DirectionalInput, Rotation};
use range_indicator::Ranges;
use scene::Scene;

pub use auto_blocking::{AutoBlocking, BlockMode, OnlyWhenInDanger, UnblockMode};
pub use clicker::{Clicker, ItemCooldown};
pub use fail_swing::{FailBox, FailSound, FailSwing, NotifyWhenFail};
pub use fight_bot::{AutoMove, FightBot, Leader, TargetFilter};
pub use range_indicator::{IndicatorColor, RangeIndicator};

/// How far the player fights.
#[derive(Config, Debug)]
pub struct FightRange {
    /// Adds to how far the game lets you hit.
    #[config(range = 0.0..=5.0, default = 1.0, suffix = "blocks")]
    pub range_increase: f64,
    /// How far to hit what is behind something.
    #[config(range = 0.0..=8.0, default = 3.0, suffix = "blocks")]
    pub through_walls_range: f64,
    /// How much farther away to aim already.
    #[config(
        range = 0.0..=7.0,
        default = 2.0..=3.0,
        suffix = "blocks",
        on_changed = Self::roll
    )]
    pub scan_range_increase: RangeInclusive<f32>,
    /// One of these, until the next attack.
    #[config(skip)]
    scan_increase: Option<f32>,
}

impl FightRange {
    fn roll(&mut self) {
        self.scan_increase = None;
    }

    fn reach(&self, player: &LocalPlayer) -> Reachable {
        let range = player.entity_range + self.range_increase;
        Reachable {
            range,
            walls_range: self.through_walls_range.min(range),
        }
    }

    /// How far away to aim already.
    fn scan_range(&mut self, reach: Reachable) -> f64 {
        let roll = || random(&self.scan_range_increase);
        reach.range + f64::from(*self.scan_increase.get_or_insert_with(roll))
    }

    /// How far from the eyes the weapon hits.
    fn attack_range(&self, player: &LocalPlayer) -> AttackRange {
        let range = player.weapon.range;
        AttackRange {
            max: range.max + self.range_increase,
            ..range
        }
    }

    /// Whether the weapon hits something that is so far from the eyes.
    fn includes(&self, distance: f64, player: &LocalPlayer) -> bool {
        let AttackRange { min, max, margin } = self.attack_range(player);
        (min - margin..=max + margin).contains(&distance)
    }
}

/// Whom to fight.
#[derive(Config, Debug)]
pub struct FightTargets {
    #[config(flatten)]
    pub selector: TargetSelector,
    /// Attacks players also while they hold a shield against you.
    #[config(default = true)]
    pub ignore_shield: bool,
}

/// When to turn to the target.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotationTiming {
    /// As soon as there is one.
    Normal,
    /// Just before a click.
    Snap,
    /// Only for the server, and only for the attack itself.
    OnTick,
}

/// How to turn to the target.
#[derive(Config, Debug)]
pub struct FightRotations {
    #[config(flatten)]
    pub smooth: CombatRotationConfig,
    pub rotation_timing: RotationTiming,
    /// Also turns to targets behind something.
    pub through_walls: bool,
    /// Does not turn while the target is where you look anyway.
    pub lazy_rotation: bool,
}

/// What has to be true for a fight.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requirement {
    /// You hold down the key that attacks, or just did.
    Click,
    /// You move the mouse.
    MouseMovement,
    Weapon,
    EmptyHand,
    /// The item in your hand has no name of its own.
    VanillaName,
    /// You do not break a block.
    NotBreaking,
}

/// Which entity gets the hit if another one is in front of the target.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raycast {
    /// The target, as if nothing was there.
    None,
    /// The other one if it is an enemy too.
    Enemy,
    /// The other one.
    #[config(default)]
    All,
}

/// Attacks the enemies around you.
#[module(category = Combat)]
#[derive(Debug)]
pub struct KillAura {
    pub clicker: Clicker,
    pub range: FightRange,
    pub target: FightTargets,
    pub rotations: FightRotations,
    pub aim_point: PointTracker,
    pub requires: MultiChoice<Requirement>,
    pub raycast: Raycast,
    pub criticals: CriticalHits,
    /// Goes on sprinting after a hit, which usually slows you down.
    #[config(default = true)]
    pub keep_sprint: bool,
    /// Fights while the inventory or a chest is open.
    #[config(default = true)]
    pub ignore_open_inventory: bool,
    /// Tells the server before an attack that the inventory is closed.
    #[config(default = true)]
    pub simulate_inventory_closing: bool,
    pub auto_blocking: Toggleable<AutoBlocking>,
    #[config(default = Toggleable::enabled(TargetRenderer::default()))]
    pub target_rendering: Toggleable<TargetRenderer>,
    pub fail_swing: Toggleable<FailSwing>,
    pub fight_bot: Toggleable<FightBot>,
    pub range_indicator: Toggleable<RangeIndicator>,
    #[config(skip)]
    scene: Option<Scene>,
    /// The ticks left until it goes on after it stopped blocking.
    #[config(skip)]
    pause: u32,
    /// The square of the distance to the closest enemy.
    #[config(skip)]
    nearest_squared: f64,
    /// Where the keys, whoever pressed them, moved the player last.
    #[config(skip)]
    last_input: DirectionalInput,
}

impl Module for KillAura {
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        let mut scene = self.scene.take();
        self.auto_blocking.disable(scene.as_mut(), cx);
        self.fail_swing.forget_misses();
        self.pause = 0;
        cx.bus().shared::<CombatManager>().set_has_target(false);
    }
}

#[handlers]
impl KillAura {
    #[on]
    fn aim(&mut self, _: &RotationUpdateEvent, cx: &mut Ctx<'_, Self>) {
        self.pause = self.pause.saturating_sub(1);
        let previous = self.scene.take().and_then(|scene| scene.target);
        if let Some(mut scene) = self.look_around(cx) {
            let player = &scene.player;
            if !player.dead
                && !player.spectator
                && (self.ignore_open_inventory || !scene.in_inventory())
                && self.is_allowed(player, cx)
            {
                scene.target = previous;
                scene.target = self.find_target(&scene, cx);
                scene.prepare_weapon();
            }
            self.scene = Some(scene);
        }
        let target = self.scene.as_ref().and_then(|scene| scene.target);
        let combat = cx.bus().shared::<CombatManager>();
        combat.set_has_target(target.is_some());
    }

    #[on(GameTickEvent, priority = FIRST)]
    fn tick(&mut self) {
        self.clicker.tick();
    }

    #[on(AttackKeyEvent)]
    fn click_by_user(&mut self) {
        self.clicker.clicked_by_user();
    }

    #[on]
    fn fight(&mut self, _: &PlayerUpdateEvent, cx: &mut Ctx<'_, Self>) {
        let Some(mut scene) = self.scene.take() else {
            return;
        };
        if !scene.player.dead && !scene.player.spectator {
            self.fight_in(&mut scene, cx);
        }
        self.scene = Some(scene);
    }

    /// Hits are not critical while the player sprints.
    #[on]
    fn stop_sprint(&mut self, event: &mut SprintEvent) {
        let Some(scene) = &self.scene else {
            return;
        };
        if matches!(
            event.source,
            SprintSource::Input | SprintSource::MovementTick
        ) && prepares_crit(self.criticals, &mut self.clicker, scene)
        {
            event.sprint = false;
        }
    }

    #[on(priority = HIGHEST)]
    fn walk(&mut self, event: &mut MovementInputEvent) {
        if !self.fight_bot.enabled {
            return;
        }
        if let Some(scene) = &self.scene {
            let will_click = self.clicker.will_click_in(1, scene);
            self.fight_bot.walk(&mut event.keys, will_click, scene);
        }
    }

    #[on(priority = MONITOR)]
    fn remember_input(&mut self, event: &MovementInputEvent) {
        self.last_input = event.keys.input;
    }

    #[on]
    fn draw(&mut self, event: &mut WorldRenderEvent, cx: &mut Ctx<'_, Self>) {
        let world = cx.world();
        let target = self.scene.as_ref().and_then(|scene| scene.target);
        let target = || world.entity(target?);
        if self.target_rendering.enabled {
            self.target_rendering.draw(event, target);
        }
        let in_inventory = self.scene.as_ref().is_some_and(Scene::in_inventory);
        let is_hidden = in_inventory
            && !self.ignore_open_inventory
            && self.range_indicator.respect_inventory_setting;
        if self.range_indicator.enabled
            && !is_hidden
            && let Some(player) = world.player_now()
        {
            let ranges = Ranges::of(&mut self.range, &player);
            let target = target();
            self.range_indicator
                .draw(event, &player, ranges, target.as_ref());
        }
    }

    #[on]
    fn draw_overlay(&mut self, event: &mut OverlayRenderEvent, cx: &mut Ctx<'_, Self>) {
        if self.target_rendering.enabled {
            let target = self.scene.as_ref().and_then(|scene| scene.target);
            let target = || cx.world().entity(target?);
            self.target_rendering.draw_overlay(event, target);
        }
    }
}

/// Finding a target, and turning to it.
impl KillAura {
    fn look_around(&mut self, cx: &Ctx<'_, Self>) -> Option<Scene> {
        /// Entities do not get closer in a tick than that.
        const MARGIN: f64 = 2.0;

        let player = cx.world().player()?;
        let reach = self.range.reach(&player);
        let mut distance = self.range.scan_range(reach);
        if self.fail_swing.enabled {
            distance = distance.max(reach.range + self.fail_swing.addition());
        }
        if self.fight_bot.enabled {
            distance = distance.max(self.fight_bot.target_filter.range);
        }
        Some(Scene::new(cx.modules()?, player, reach, distance + MARGIN))
    }

    /// Whether everything is as the user requires it.
    fn is_allowed(&self, player: &LocalPlayer, cx: &Ctx<'_, Self>) -> bool {
        let weapon = &player.weapon;
        let input = || cx.bus().shared::<InputTracker>();
        self.requires.iter().all(|requirement| match requirement {
            Requirement::Click => {
                player.attack_key || input().pressed_attack_within(Duration::from_millis(250))
            }
            Requirement::MouseMovement => input().moved_mouse_within(Duration::from_millis(100)),
            Requirement::Weapon => {
                let kinds = [WeaponKind::Sword, WeaponKind::Axe, WeaponKind::Mace];
                kinds.contains(&weapon.kind) || weapon.has_knockback
            }
            Requirement::EmptyHand => weapon.empty,
            Requirement::VanillaName => !weapon.has_custom_name,
            Requirement::NotBreaking => !player.breaking,
        })
    }

    /// The enemies of the scene, the most important one first.
    fn enemies<'a>(&mut self, scene: &'a Scene) -> Vec<&'a Entity> {
        let player = &scene.player;
        let selector = &self.target.selector;
        let mut enemies = selector.select(player, &scene.entities, &scene.modules);
        if !self.target.ignore_shield && !scene.breaks_shields {
            enemies.retain(|enemy| {
                enemy.status.category != Some(TargetCategory::Players)
                    || !scene.world.blocks_hits(enemy.id)
            });
        }
        self.nearest_squared = enemies
            .iter()
            .map(|enemy| distance_squared(player, enemy))
            .fold(f64::INFINITY, f64::min);
        enemies
    }

    /// Turns to a target, and returns it.
    fn find_target(&mut self, scene: &Scene, cx: &Ctx<'_, Self>) -> Option<i32> {
        let reach = scene.reach;
        // Nobody is worth to be aimed at from far away while someone else is close.
        let range = if self.nearest_squared > reach.range * reach.range {
            self.range.scan_range(reach)
        } else {
            reach.range
        };
        let enemies = self.enemies(scene);
        let within = |range: f64| {
            move |enemy: &&Entity| distance_squared(&scene.player, enemy) <= range * range
        };
        let (close, far): (Vec<_>, Vec<_>) = enemies
            .iter()
            .copied()
            .filter(within(range))
            .partition(within(reach.range));
        let target = close
            .into_iter()
            .chain(far)
            .find(|enemy| self.turn_to(enemy, Reachable { range, ..reach }, scene, cx));
        if let Some(target) = target {
            return Some(target.id);
        }
        if !self.fight_bot.enabled {
            return None;
        }

        let target = self.fight_bot.find_target(&enemies, scene);
        let camera = scene.player.view.rotation.yaw;
        let mut rotation = Rotation::new(self.last_input.movement_yaw(camera), 0.0);
        if let Some(target) = target {
            let center = target.hitbox.center();
            rotation.pitch = Rotation::looking_at(center, scene.player.view.eyes).pitch;
        }
        self.request(rotation, None, scene, cx);
        target.map(|target| target.id)
    }

    /// Turns to an entity, unless it is not the time for that yet. Returns whether the
    /// player reaches it.
    fn turn_to(
        &mut self,
        entity: &Entity,
        reach: Reachable,
        scene: &Scene,
        cx: &Ctx<'_, Self>,
    ) -> bool {
        let rotations = cx.rotations();
        let Some(rotation) = self.find_rotation(entity, reach, scene, &rotations) else {
            return false;
        };
        let ticks = self.rotations.smooth.ticks_to(rotation, &rotations);
        let turns = match self.rotations.rotation_timing {
            RotationTiming::Normal => true,
            RotationTiming::Snap => self.clicker.will_click_in(ticks.max(1), scene),
            // Or it could not be ready in time.
            RotationTiming::OnTick => ticks > 1,
        };
        if turns {
            self.request(rotation, Some(entity), scene, cx);
        }
        true
    }

    fn request(
        &self,
        rotation: Rotation,
        entity: Option<&Entity>,
        scene: &Scene,
        cx: &Ctx<'_, Self>,
    ) {
        let target = self.rotations.smooth.target(rotation);
        let mut target = target.consider_inventory(!self.ignore_open_inventory);
        target.entity = entity.map(|entity| AimBox {
            eyes: scene.player.view.eyes,
            min: entity.hitbox.min,
            max: entity.hitbox.max,
        });
        cx.rotate(target, RequestPriority::IMPORTANT_FOR_USAGE_2);
    }

    /// The best rotation to hit an entity with.
    fn find_rotation(
        &mut self,
        entity: &Entity,
        reach: Reachable,
        scene: &Scene,
        rotations: &RotationManager,
    ) -> Option<Rotation> {
        let player = &scene.player;
        if self.rotations.lazy_rotation {
            let current = rotations.current().unwrap_or(player.view.rotation);
            if scene.hit(entity, current, reach).is_some() {
                return Some(current);
            }
        }
        let eyes = player.view.eyes;
        let movement = player.position - player.last_position;
        let point = self
            .aim_point
            .find(eyes, entity, movement.x.hypot(movement.z));
        let look = |reach| {
            look_at_box(eyes, &point.hitbox, reach, point.position, |from, to| {
                scene.world.is_free(from, to, Shapes::Outline)
            })
        };
        look(reach).or_else(|| {
            let walls_range = reach.range;
            let through_walls = self.rotations.through_walls;
            through_walls.then(|| {
                look(Reachable {
                    walls_range,
                    ..reach
                })
            })?
        })
    }
}

/// Fighting.
impl KillAura {
    fn fight_in(&mut self, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        self.update_blocking(scene, cx);
        if self.pause > 0 {
            return;
        }
        if cx.bus().shared::<CombatManager>().is_paused() {
            self.auto_blocking.stop(false, scene, cx);
            return;
        }
        let Some(target) = scene.target() else {
            self.miss_or_unblock(None, scene, cx);
            return;
        };
        if !self.is_allowed(&scene.player, cx) {
            return;
        }

        let rotations = cx.rotations();
        let on_tick = match self.rotations.rotation_timing {
            RotationTiming::OnTick => self.find_rotation(target, scene.reach, scene, &rotations),
            _ => None,
        };
        let rotation = rotations.normalized(
            on_tick
                .or_else(|| rotations.current())
                .unwrap_or(scene.player.view.rotation),
        );
        let mut victim = target.id;
        if let Some(EntityHit { entity, .. }) = self.in_crosshair(rotation, scene) {
            victim = entity.id;
            if self.target.selector.fights(&entity.status, &scene.modules) {
                scene.target = Some(victim);
            }
        }
        self.attack(victim, rotation, scene, cx);
    }

    fn update_blocking(&mut self, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        if !self.auto_blocking.enabled {
            if self.auto_blocking.is_blocking() {
                self.auto_blocking.disable(Some(scene), cx);
            }
            return;
        }
        let enemies = if self.auto_blocking.only_when_in_danger.enabled {
            self.enemies(scene)
        } else {
            Vec::new()
        };
        self.auto_blocking.look_around(&enemies, scene);
    }

    /// What the player looks at with `rotation`, if [`raycast`](Self::raycast) counts it.
    fn in_crosshair<'a>(&self, rotation: Rotation, scene: &'a Scene) -> Option<EntityHit<'a>> {
        let selector = &self.target.selector;
        let entities = scene.entities.iter().filter(|entity| match self.raycast {
            Raycast::None => false,
            Raycast::Enemy => selector.fights(&entity.status, &scene.modules),
            Raycast::All => true,
        });
        entity_in_crosshair(
            entities,
            scene.player.view.eyes,
            rotation,
            scene.reach.range,
        )
    }

    /// Attacks an entity if it is in reach and time for that, or else blocks.
    fn attack(&mut self, victim: i32, rotation: Rotation, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        self.auto_blocking.pose();
        let Some(entity) = scene.entity(victim) else {
            return;
        };
        let eyes = scene.player.view.eyes;
        let hit = scene.hit(entity, rotation, scene.reach);
        if !hit.is_some_and(|point| self.range.includes(eyes.distance(point), &scene.player)) {
            let scan_range = self.range.scan_range(scene.reach);
            let distance = scene.player.hitbox.distance_squared(entity.eyes);
            let blocks = self.auto_blocking.enabled && self.auto_blocking.on_scan_range;
            if blocks && distance <= scan_range * scan_range {
                self.block_again(scene, cx);
            } else {
                self.miss_or_unblock(Some(victim), scene, cx);
            }
            return;
        }

        let criticals = self.criticals;
        if !self.clicker.will_click_in(0, scene)
            || !scene.can_attack(criticals)
            || self.auto_blocking.enabled && self.auto_blocking.comes_first(scene)
        {
            self.block_again(scene, cx);
            return;
        }
        let turn = self.rotations.rotation_timing == RotationTiming::OnTick;
        let turn = turn.then_some(rotation);
        if !self.prepare_clicks(turn, scene, cx) {
            return;
        }
        let keep_sprint = self.keep_sprint && !prepares_crit(criticals, &mut self.clicker, scene);
        self.clicker.click(scene, |scene| {
            if !scene.can_attack(criticals) {
                return false;
            }
            cx.act(PlayerAction::Attack {
                entity: victim,
                keep_sprint,
            });
            scene.swing();
            self.range.roll();
            self.auto_blocking.attacked();
            true
        });
        self.finish_clicks(turn, scene, cx);
    }

    /// Does what has to be done before the clicks of this tick. Returns `false` if there
    /// must not be any.
    fn prepare_clicks(
        &mut self,
        turn: Option<Rotation>,
        scene: &mut Scene,
        cx: &Ctx<'_, Self>,
    ) -> bool {
        if !self.clicker.can_click(scene) {
            return false;
        }
        let blocking = &mut self.auto_blocking;
        if scene.player.blocking || blocking.is_blocking() {
            if !blocking.enabled {
                return false;
            }
            if blocking.stop(true, scene, cx) && blocking.pause_ticks() > 0 {
                self.pause = blocking.pause_ticks();
                return false;
            }
        } else if scene.player.uses_item {
            return false;
        }

        if self.simulate_inventory_closing && scene.inventory_open {
            cx.act(PlayerAction::SendCloseInventory);
        }
        if let Some(rotation) = turn {
            cx.act(PlayerAction::SendRotation(rotation));
        }
        true
    }

    fn finish_clicks(&mut self, turn: Option<Rotation>, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        if let Some(Rotation { yaw, .. }) = turn {
            let camera = scene.player.view.rotation;
            // Without a jump by a full turn.
            let yaw = yaw + wrap_degrees(camera.yaw - yaw);
            cx.act(PlayerAction::SendRotation(Rotation::new(yaw, camera.pitch)));
        }
        if self.auto_blocking.enabled && self.auto_blocking.reblock_ticks() == 0 {
            self.block(scene, cx);
        }
    }

    /// Blocks, if the last click is long enough ago.
    fn block_again(&mut self, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        if self.auto_blocking.enabled
            && self.clicker.ticks_since_last_click >= self.auto_blocking.reblock_ticks()
        {
            self.block(scene, cx);
        }
    }

    fn block(&mut self, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        let rotation = cx.rotations().current();
        let rotation = rotation.unwrap_or(scene.player.view.rotation);
        let facing = match self.in_crosshair(rotation, scene) {
            Some(EntityHit { entity, point }) => Interact::Entity {
                id: entity.id,
                point,
            },
            None => Interact::Block,
        };
        self.auto_blocking.start(scene, rotation, facing, cx);
    }

    /// Nobody can be hit: stops blocking, or swings nevertheless.
    fn miss_or_unblock(&mut self, target: Option<i32>, scene: &mut Scene, cx: &Ctx<'_, Self>) {
        if self.auto_blocking.stop(false, scene, cx) && self.auto_blocking.pause_ticks() > 0 {
            self.pause = self.auto_blocking.pause_ticks();
            return;
        }
        let has_hands =
            !scene.in_inventory() || self.ignore_open_inventory || self.simulate_inventory_closing;
        if !self.fail_swing.enabled
            || !has_hands
            || !scene.can_attack(CriticalHits::Ignore)
            || !self.is_allowed(&scene.player, cx)
        {
            return;
        }
        let selector = &self.target.selector;
        let is_enemy = |entity: &Entity| selector.fights(&entity.status, &scene.modules);
        let rotation = cx.rotations().current();
        let rotation = rotation.unwrap_or(scene.player.view.rotation);
        let Some(miss) = self.fail_swing.find_miss(target, rotation, is_enemy, scene) else {
            return;
        };

        self.auto_blocking.pose();
        if !self.prepare_clicks(None, scene, cx) {
            return;
        }
        self.clicker.click(scene, |scene| {
            cx.act(PlayerAction::Miss);
            scene.miss();
            self.fail_swing.notify(miss, cx);
            true
        });
        self.finish_clicks(None, scene, cx);
    }
}

/// Whether the player is about to do a critical hit, for which it must not sprint.
fn prepares_crit(criticals: CriticalHits, clicker: &mut Clicker, scene: &Scene) -> bool {
    criticals != CriticalHits::Ignore
        && !scene.player.on_ground
        && scene.target.is_some()
        && clicker.will_click_in(1, scene)
}
