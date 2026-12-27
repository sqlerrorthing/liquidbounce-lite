//! [`KillAura`] against entities in an empty world, and with a wall in it.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use client::action::{Block, Interact, PlayerAction};
use client::clicking::ClickTechnique;
use client::event::{
    AttackEntityEvent, BlockingEvent, GameTickEvent, MovementInputEvent, PlayerUpdateEvent,
    SprintEvent, SprintSource, WorldRenderEvent,
};
use client::item::Hand;
use client::modules::combat::auto_weapon::{ChangeOn, WeaponPriority};
use client::modules::combat::kill_aura::{RotationTiming, UnblockMode};
use client::modules::combat::{AutoWeapon, KillAura};
use client::render::{Camera, Shape};
use client::rotation::PlayerLook;
use client::target::{EntityStatus, TargetCategory};
use client::weapon::{WeaponEnchantments, WeaponItem, Weapons};
use client::world::{
    AttackRange, Crosshair, Entity, LocalPlayer, Shapes, Weapon, WeaponKind, World, WorldCtx,
};
use client::{Aabb, Client, DVec3, DirectionalInput, MovementKeys, PlayerState, PlayerView};
use module::ModuleHandle;
use module::configuration::{self, Config};
use module::events::EventBus;
use parking_lot::Mutex;

const EYES: DVec3 = DVec3::new(0.0, 1.62, 0.0);
const TARGET: i32 = 7;
const HIT: PlayerAction = PlayerAction::Attack {
    entity: TARGET,
    keep_sprint: true,
};

#[derive(Debug, Default)]
struct Scenery {
    player: LocalPlayer,
    entities: Vec<Entity>,
    wall: Option<Aabb>,
    weapons: Weapons,
    /// Whether the entities hold up shields.
    shields: bool,
}

#[derive(Debug, Clone, Default)]
struct Arena(Arc<Mutex<Scenery>>);

impl World for Arena {
    fn player(&self) -> Option<LocalPlayer> {
        Some(self.0.lock().player)
    }

    fn weapons(&self) -> Weapons {
        self.0.lock().weapons
    }

    fn entities(&self, distance: f64) -> Vec<Entity> {
        let scenery = self.0.lock();
        let is_close = |entity: &&Entity| entity.hitbox.distance_squared(EYES) <= distance.powi(2);
        scenery.entities.iter().filter(is_close).cloned().collect()
    }

    fn entity(&self, id: i32) -> Option<Entity> {
        let scenery = self.0.lock();
        scenery.entities.iter().find(|it| it.id == id).cloned()
    }

    fn find_player(&self, _: &str) -> Option<DVec3> {
        None
    }

    fn is_free(&self, from: DVec3, to: DVec3, _: Shapes) -> bool {
        let wall = self.0.lock().wall;
        wall.is_none_or(|wall| wall.clip(from, to).is_none())
    }

    fn collides(&self, aabb: &Aabb) -> bool {
        let wall = self.0.lock().wall;
        wall.is_some_and(|wall| wall.intersects(aabb))
    }

    fn position_in(&self, id: i32, _: u32) -> Option<DVec3> {
        let player = self.0.lock().player;
        if id == player.id {
            return Some(player.position);
        }
        self.entity(id).map(|entity| entity.position)
    }

    fn landing(&self, _: DVec3, _: u32) -> Option<u32> {
        None
    }

    fn blocks_hits(&self, _: i32) -> bool {
        self.0.lock().shields
    }
}

/// A box of the size of a player, with its feet at `position`.
fn body(position: DVec3) -> Aabb {
    let half = DVec3::new(0.3, 0.0, 0.3);
    Aabb::new(position - half, position + half + DVec3::Y * 1.8)
}

fn zombie(id: i32, position: DVec3) -> Entity {
    Entity {
        id,
        status: EntityStatus {
            kind: "minecraft:zombie".into(),
            category: Some(TargetCategory::Hostile),
            living: true,
            alive: true,
            attackable: true,
            ..EntityStatus::default()
        },
        position,
        last_position: position,
        eyes: position + EYES,
        hitbox: body(position),
        pickable: true,
        pickable_from_inside: true,
        health: 20.0,
        max_health: 20.0,
        ..Entity::default()
    }
}

/// The module with a sword that takes `delay` ticks from one hit to the next.
struct Fight {
    client: Client,
    arena: Arena,
    aura: ModuleHandle<KillAura>,
}

impl Fight {
    fn new(delay: f32, entities: Vec<Entity>) -> Self {
        let player = LocalPlayer {
            view: PlayerView {
                eyes: EYES,
                ..PlayerView::default()
            },
            hitbox: body(DVec3::ZERO),
            on_ground: true,
            can_crit: true,
            entity_range: 3.0,
            weapon: Weapon {
                usable: true,
                range: AttackRange {
                    max: 3.0,
                    ..AttackRange::default()
                },
                ..Weapon::default()
            },
            attack_delay: delay,
            has_cooldown: true,
            ..LocalPlayer::default()
        };
        let arena = Arena(Arc::new(Mutex::new(Scenery {
            player,
            entities,
            ..Scenery::default()
        })));
        let client = Client::new();
        client.set_world(arena.clone());
        let aura = client.modules().get::<KillAura>().unwrap();
        aura.enable();
        Self {
            client,
            arena,
            aura,
        }
    }

    /// Runs a tick as the game does, and returns what the module does in it.
    fn tick(&self) -> Vec<PlayerAction> {
        let client = &self.client;
        client.timer().frame_ticks(1, 0);
        client.start_tick();
        let view = self.arena.0.lock().player.view;
        let look = PlayerLook {
            view,
            ..PlayerLook::default()
        };
        let _ = client.rotations().update(client.bus(), look);
        client.bus().post(GameTickEvent {
            player: Some(view),
            keys: MovementKeys::default(),
        });
        client.bus().post(PlayerUpdateEvent::default());

        let actions = client.actions().take();
        for action in &actions {
            match action {
                PlayerAction::Attack { .. } | PlayerAction::Miss => {
                    client.combat().restart_cooldown(&client.timer());
                }
                PlayerAction::Block(Block { hand, .. }) => {
                    self.use_item(true);
                    client.bus().post(BlockingEvent { hand: *hand });
                }
                PlayerAction::StopUsingItem => self.use_item(false),
                _ => {}
            }
        }
        actions
    }

    /// Runs ticks as fast as the game does, with a click in each of them. Without that there
    /// is only one for sure when the cooldown ends.
    fn real_ticks(&self, ticks: usize) -> Vec<Vec<PlayerAction>> {
        {
            let clicker = &mut self.aura.write().unwrap().clicker;
            clicker.technique = ClickTechnique::Constant;
            clicker.cps = 30..=30;
        }
        let tick = |_| {
            thread::sleep(Duration::from_millis(50));
            self.tick()
        };
        (0..ticks).map(tick).collect()
    }

    fn use_item(&self, uses_item: bool) {
        let player = &mut self.arena.0.lock().player;
        player.uses_item = uses_item;
        player.blocking = uses_item;
    }

    /// Whether the module does `action` in the next `ticks` ticks.
    fn does(&self, action: PlayerAction, ticks: usize) -> bool {
        let actions: Vec<_> = (0..ticks).flat_map(|_| self.tick()).collect();
        actions.contains(&action)
    }
}

#[test]
fn hits_the_target_whenever_the_cooldown_is_over() {
    let near = zombie(TARGET, DVec3::new(2.0, 0.0, 2.0));
    let far = zombie(8, DVec3::new(0.0, 0.0, 9.0));
    let fight = Fight::new(12.5, vec![far, near.clone()]);
    let hits: Vec<_> = (0..60).filter(|_| fight.tick().contains(&HIT)).collect();
    assert!(hits.len() >= 4, "{hits:?}");
    // The first one may be late, as the player has to turn around.
    let intervals: Vec<_> = hits.windows(2).map(|hits| hits[1] - hits[0]).collect();
    assert!(intervals.iter().all(|ticks| *ticks == 12), "{intervals:?}");

    let look = fight.client.rotations().current().unwrap();
    let end = EYES + look.direction_vector() * 3.0;
    assert!(near.hitbox.clip(EYES, end).is_some(), "looks at it");
    assert!(fight.client.combat().is_in_combat());
}

#[test]
fn walls_make_the_reach_shorter() {
    let fight = Fight::new(5.0, vec![zombie(TARGET, DVec3::new(0.0, 0.0, 3.6))]);
    fight.arena.0.lock().wall = Some(Aabb::new(
        DVec3::new(-9.0, 0.0, 1.0),
        DVec3::new(9.0, 9.0, 1.2),
    ));
    assert!(!fight.does(HIT, 20));
    fight.aura.write().unwrap().range.through_walls_range = 4.0;
    assert!(fight.real_ticks(10).concat().contains(&HIT));
}

#[test]
fn blocks_between_the_hits() {
    let fight = Fight::new(10.0, vec![zombie(TARGET, DVec3::new(0.0, 0.0, 2.5))]);
    fight.arena.0.lock().player.blocking_hand = Some(Hand::Off);
    fight.aura.write().unwrap().auto_blocking.enabled = true;

    let blocks = |action: &PlayerAction| matches!(action, PlayerAction::Block(_));
    let ticks: Vec<_> = (0..40).map(|_| fight.tick()).collect();
    let hits: Vec<_> = ticks.iter().filter(|it| it.contains(&HIT)).collect();
    assert!(hits.len() >= 3, "{ticks:?}");
    for actions in &hits[1..] {
        let [PlayerAction::StopUsingItem, HIT, PlayerAction::Block(block)] = actions[..] else {
            panic!("{actions:?}");
        };
        assert_eq!(block.hand, Hand::Off);
        assert!(matches!(
            block.interact,
            Interact::Entity { id: TARGET, .. }
        ));
    }

    // With a pause the hit comes a tick after the end of the block, and the block two after it.
    {
        let blocking = &mut fight.aura.write().unwrap().auto_blocking;
        blocking.set("pause_on_unblock", 1..=1_u32).unwrap();
        blocking.set("reblock", 2..=2_u32).unwrap();
    }
    let ticks = fight.real_ticks(30);
    let last_hit = ticks.iter().rposition(|it| it.contains(&HIT)).unwrap();
    let hit = ticks[..last_hit]
        .iter()
        .rposition(|it| it.contains(&HIT))
        .unwrap();
    assert_eq!(ticks[hit - 1], [PlayerAction::StopUsingItem]);
    assert_eq!(ticks[hit], [HIT]);
    assert_eq!(ticks[hit + 1], []);
    assert!(ticks[hit + 2].iter().any(blocks), "{ticks:?}");

    fight.aura.write().unwrap().auto_blocking.unblock_mode = UnblockMode::None;
    assert!(!fight.does(PlayerAction::StopUsingItem, 40));
    fight.aura.disable();
    assert_eq!(fight.client.actions().take(), [PlayerAction::StopUsingItem]);
}

#[test]
fn turns_only_for_the_server_and_back() {
    let fight = Fight::new(5.0, vec![zombie(TARGET, DVec3::new(-2.5, 0.0, 0.0))]);
    fight.aura.write().unwrap().rotations.rotation_timing = RotationTiming::OnTick;
    let actions = (0..30).map(|_| fight.tick()).find(|it| !it.is_empty());
    let [
        PlayerAction::SendRotation(there),
        HIT,
        PlayerAction::SendRotation(back),
    ] = actions.unwrap()[..]
    else {
        panic!("no hit");
    };
    assert!((there.yaw - 90.0).abs() < 10.0, "{there:?}");
    assert!(back.yaw.abs() < 0.01 && back.pitch.abs() < 0.01, "{back:?}");
}

#[test]
fn misses_who_is_too_far_away() {
    let fight = Fight::new(5.0, vec![zombie(TARGET, DVec3::new(0.0, 0.0, 6.0))]);
    assert!(!fight.does(PlayerAction::Miss, 20));
    fight.aura.write().unwrap().fail_swing.enabled = true;
    assert!(!fight.does(PlayerAction::Miss, 20));
    fight.arena.0.lock().player.crosshair = Crosshair::Miss;
    let actions = fight.real_ticks(5).concat();
    assert!(actions.contains(&PlayerAction::Miss), "{actions:?}");
    assert!(!fight.does(HIT, 20));
}

#[test]
fn fight_bot_goes_to_the_back_of_its_target() {
    // It looks away from the player, to +x.
    let mut target = zombie(TARGET, DVec3::new(10.0, 0.0, 0.0));
    target.rotation.yaw = -90.0;
    let fight = Fight::new(5.0, vec![target.clone()]);
    fight.arena.0.lock().player.jumping = false;
    {
        let mut aura = fight.aura.write().unwrap();
        aura.fight_bot.enabled = true;
        aura.fight_bot.target_filter.not_when_void = false;
    }
    let walk = || {
        fight.tick();
        let keys = MovementKeys::default();
        fight.client.bus().post(MovementInputEvent { keys }).keys
    };
    // Yaw 0 looks to +z, and +x is on the left then.
    let left = DirectionalInput {
        left: true,
        ..DirectionalInput::default()
    };
    let keys = walk();
    assert_eq!((keys.input, keys.jump), (left, false));

    // Now it comes for the player, who jumps at it.
    target.rotation.yaw = 90.0;
    fight.arena.0.lock().entities = vec![target];
    assert!(walk().jump);
}

#[test]
fn does_not_sprint_before_a_critical_hit() {
    let fight = Fight::new(5.0, vec![zombie(TARGET, DVec3::new(0.0, 0.0, 2.0))]);
    let sprints = || {
        let event = SprintEvent {
            player: PlayerState::default(),
            source: SprintSource::MovementTick,
            sprint: true,
        };
        fight.client.bus().post(event).sprint
    };
    let sprints_in = |ticks: usize| {
        (0..ticks)
            .map(|_| {
                fight.tick();
                sprints()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        sprints_in(20),
        [true; 20],
        "hits on the ground are not critical"
    );
    {
        let player = &mut fight.arena.0.lock().player;
        player.on_ground = false;
        player.fall_distance = 0.5;
        player.velocity.y = -0.3;
    }
    assert!(sprints_in(20).contains(&false));
}

#[test]
fn marks_its_target_where_it_is_between_two_ticks() {
    let zombie = Entity {
        last_position: DVec3::new(0.0, 0.0, 2.0),
        age: 1,
        ..zombie(TARGET, DVec3::new(0.0, 0.0, 3.0))
    };
    let fight = Fight::new(1.0, vec![zombie]);
    let marks = || {
        let frame = fight.client.bus().post(WorldRenderEvent {
            camera: Camera::default(),
            partial_ticks: 0.5,
            drawings: Vec::new(),
        });
        let shapes = frame.drawings.into_iter().map(|drawing| drawing.shape);
        let mark = |shape| match shape {
            Shape::Disk { center, .. } => Some(center),
            _ => None,
        };
        shapes.filter_map(mark).collect::<Vec<_>>()
    };

    assert_eq!(marks(), []);
    fight.tick();
    assert_eq!(marks(), [DVec3::new(0.0, 0.0, 2.5)]);
}

const SWORD: WeaponItem = weapon(WeaponKind::Sword, 7.0, 1.6);
const AXE: WeaponItem = weapon(WeaponKind::Axe, 9.0, 1.0);
const MACE: WeaponItem = weapon(WeaponKind::Mace, 6.0, 0.6);

const fn weapon(kind: WeaponKind, base_damage: f64, attack_speed: f64) -> WeaponItem {
    WeaponItem {
        kind,
        base_damage,
        attack_speed,
        enchantments: WeaponEnchantments {
            sharpness: 0,
            smite: 0,
            bane_of_arthropods: 0,
            knockback: 0,
            fire_aspect: 0,
            sweeping_edge: 0,
            looting: 0,
            unbreaking: 0,
            mending: 0,
            vanishing_curse: 0,
        },
        durability: 100,
        enchantability: 10,
    }
}

/// A fight with such items in the hotbar, and [`AutoWeapon`].
fn armed(delay: f32, items: &[WeaponItem]) -> (Fight, ModuleHandle<AutoWeapon>) {
    let fight = Fight::new(delay, vec![zombie(TARGET, DVec3::new(0.0, 0.0, 2.0))]);
    let mut weapons = Weapons {
        hand: weapon(WeaponKind::Other, 1.0, 4.0),
        ..Weapons::default()
    };
    for (slot, item) in weapons.hotbar.iter_mut().zip(items) {
        *slot = Some(*item);
    }
    fight.arena.0.lock().weapons = weapons;
    let auto_weapon = fight.client.modules().get::<AutoWeapon>().unwrap();
    auto_weapon.enable();
    (fight, auto_weapon)
}

#[test]
fn takes_the_best_weapon_for_a_hit() {
    let sharp = WeaponItem {
        enchantments: WeaponEnchantments {
            sharpness: 3,
            ..WeaponEnchantments::default()
        },
        ..SWORD
    };
    let pushing = WeaponItem {
        base_damage: 4.0,
        enchantments: WeaponEnchantments {
            knockback: 2,
            ..WeaponEnchantments::default()
        },
        ..SWORD
    };
    let (fight, auto_weapon) = armed(5.0, &[AXE, SWORD, sharp, pushing, MACE]);
    let taken = || {
        fight.client.hotbar().reset();
        fight.client.bus().post(AttackEntityEvent {
            entity: TARGET,
            cancelled: false,
        });
        fight.client.hotbar().slot()
    };
    assert_eq!(taken(), Some(2));
    auto_weapon.write().unwrap().priority = WeaponPriority::Knockback;
    assert_eq!(taken(), Some(3));
    fight.arena.0.lock().shields = true;
    assert_eq!(taken(), Some(0));
    fight.arena.0.lock().weapons.can_smash = true;
    assert_eq!(taken(), Some(4));
    fight.arena.0.lock().weapons.consumes_main_hand = true;
    assert_eq!(taken(), None);
}

#[test]
fn does_not_wait_to_break_a_shield_with_another_weapon() {
    let (fight, auto_weapon) = armed(1000.0, &[SWORD, AXE]);
    auto_weapon.write().unwrap().change_on = ChangeOn::Target.into();
    let hits = || fight.real_ticks(10).concat().contains(&HIT);
    assert!(!hits());
    assert_eq!(fight.client.hotbar().slot(), Some(0));
    fight.arena.0.lock().shields = true;
    assert!(hits());
    assert_eq!(fight.client.hotbar().slot(), Some(1));
    auto_weapon.disable();
    assert_eq!(fight.client.hotbar().slot(), None);
    assert!(!hits(), "the sword breaks no shield");
}

#[derive(Config, Debug)]
#[config(running = Self::can_run)]
struct OnLand {
    while_swimming: bool,
    #[config(skip)]
    ticks: u32,
}

#[configuration::handlers]
impl OnLand {
    fn can_run(&self, bus: &EventBus) -> bool {
        self.while_swimming || bus.world().player().is_some_and(|it| !it.swimming)
    }

    #[on(PlayerUpdateEvent)]
    fn count(&mut self) {
        self.ticks += 1;
    }
}

#[derive(Config, Debug)]
struct Walker {
    on_land: OnLand,
}

#[test]
fn conditions_see_the_player_of_the_tick() {
    let fight = Fight::new(5.0, Vec::new());
    let bus = fight.client.bus();
    let walker = bus.register(Walker::default());
    let ticks = || {
        bus.post(PlayerUpdateEvent::default());
        walker.read().unwrap().on_land.ticks
    };
    let swim = |swimming| fight.arena.0.lock().player.swimming = swimming;

    fight.client.start_tick();
    assert_eq!(ticks(), 1);
    swim(true);
    assert_eq!(ticks(), 2, "the game is not asked again in the same tick");
    fight.client.start_tick();
    assert_eq!(ticks(), 2);
    swim(false);
    assert!(!bus.world().player_now().unwrap().swimming);
    assert_eq!(ticks(), 3, "whoever looked again did so for everyone");
    swim(true);
    fight.client.change_world();
    assert_eq!(ticks(), 3);
    walker.write().unwrap().on_land.while_swimming = true;
    assert_eq!(ticks(), 4);
}
