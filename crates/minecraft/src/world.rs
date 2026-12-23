//! Answers what modules ask about the world, see [`client::world`].
//!
//! They ask on the game's thread, while a hook emits an event.

use client::item::Hand;
use client::world::{self, AttackRange, Crosshair, Shapes, Weapon, WeaponKind, World};
use client::{Aabb, DVec3, Rotation};
use patchit::jni::JavaVM;
use patchit::prelude::*;
use patchit::{Env, Error, Result};

use crate::java::{JavaList, JavaOptional};
use crate::keys::is_held;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::multiplayer::ClientLevel;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::component::{
    DataComponentGetter, DataComponentHolder, DataComponents,
};
use crate::net::minecraft::core::{BlockPos, HolderSet, TypedInstance};
use crate::net::minecraft::tags::ItemTags;
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::effect::MobEffects;
use crate::net::minecraft::world::entity::ai::attributes::Attributes;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, EntitySelector, LivingEntity};
use crate::net::minecraft::world::item::component::BlocksAttacks;
use crate::net::minecraft::world::item::enchantment::Enchantments;
use crate::net::minecraft::world::item::{ItemStack, ItemUseAnimation, MaceItem};
use crate::net::minecraft::world::level::block::WebBlock;
use crate::net::minecraft::world::level::block::state::BlockBehaviour_BlockStateBase;
use crate::net::minecraft::world::level::{CollisionGetter, Level};
use crate::net::minecraft::world::phys::{AABB, BlockHitResult, HitResult, HitResult_Type};
use crate::net::minecraft::world::scores::{DisplaySlot, Objective, ScoreHolder, Scoreboard};
use crate::player::{clip, dvec3, is_chest_open, is_inventory_open, player_view, vec3};
use crate::simulation;
use crate::status::{enchantment_level, unsigned};
use crate::target::{entity_status, is};

/// What a server calls the score under the names of players if it is their health.
const HEALTH_NAMES: [&str; 5] = ["❤", "HP", "Health", "Здоровья", "Здоровье"];
/// A weapon that attacks this often has no cooldown.
const NO_COOLDOWN_SPEED: f64 = 20.0;

/// Whatever world the player is in.
#[derive(Debug)]
pub struct GameWorld;

impl World for GameWorld {
    fn player(&self) -> Option<world::LocalPlayer> {
        ask(|env, game| game.read_player(env))
    }

    fn entities(&self, distance: f64) -> Vec<world::Entity> {
        ask(|env, game| game.entities_within(env, distance)).unwrap_or_default()
    }

    fn entity(&self, id: i32) -> Option<world::Entity> {
        ask(|env, game| {
            let entity = game.level.get_entity(env, id)?;
            if entity.is_null() {
                return Ok(None);
            }
            let hitbox = entity.get_bounding_box(env)?;
            let hitbox = read_box(env, &hitbox)?;
            let scores = HealthScores::find(env, &game.level)?;
            let entity = game.read_entity(env, &entity, hitbox, scores.as_ref())?;
            Ok(Some(entity))
        })?
    }

    fn find_player(&self, name: &str) -> Option<DVec3> {
        ask(|env, game| {
            let players = game.level.players(env)?;
            let players = env.cast_local::<JavaList>(players)?;
            for index in 0..players.size(env)? {
                let player = players.get(env, index)?;
                let player = env.cast_local::<Player>(player)?;
                if player.get_scoreboard_name(env)?.to_string() == name {
                    let position = AsRef::<Entity>::as_ref(&player).position(env)?;
                    return Ok(Some(dvec3(env, &position)?));
                }
            }
            Ok(None)
        })?
    }

    fn is_free(&self, from: DVec3, to: DVec3, shapes: Shapes) -> bool {
        ask(|env, game| {
            let (from, to) = (vec3(env, from)?, vec3(env, to)?);
            let hit = clip(env, game.player.as_ref(), &from, &to, shapes)?;
            is_miss(env, hit.as_ref())
        })
        .unwrap_or(true)
    }

    fn collides(&self, aabb: &Aabb) -> bool {
        ask(|env, game| {
            let aabb = write_box(env, aabb)?;
            let level: &CollisionGetter = game.level.as_ref();
            Ok(!level.no_block_collision_entity_aabb(env, &game.player, &aabb)?)
        })
        .unwrap_or(false)
    }

    fn position_in(&self, entity: i32, ticks: u32) -> Option<DVec3> {
        ask(|env, game| {
            let entity = game.level.get_entity(env, entity)?;
            if entity.is_null() {
                return Ok(None);
            }
            simulation::position_in(env, &entity, ticks).map(Some)
        })?
    }

    fn landing(&self, motion: DVec3, ticks: u32) -> Option<u32> {
        ask(|env, game| simulation::landing(env, &game.player, motion, ticks))?
    }

    fn blocks_hits(&self, entity: i32) -> bool {
        ask(|env, game| {
            let entity = game.level.get_entity(env, entity)?;
            Ok(is::<LivingEntity>(env, &entity)? && {
                let entity = env.cast_local::<LivingEntity>(entity)?;
                game.blocks_hits(env, &entity)?
            })
        })
        .unwrap_or(false)
    }
}

/// Lets `f` find something out. `None` outside of a world, and if the game throws.
fn ask<T>(f: impl for<'local> FnOnce(&mut Env<'local>, &Game<'local>) -> Result<T>) -> Option<T> {
    let answer = JavaVM::singleton().map_err(Error::from).and_then(|vm| {
        vm.attach_current_thread(|env| {
            let minecraft = Minecraft::get_instance(env)?;
            let (level, player) = (minecraft.level(env)?, minecraft.player(env)?);
            if level.is_null() || player.is_null() {
                return Ok(None);
            }
            let game = Game {
                minecraft,
                level,
                player,
            };
            f(env, &game).map(Some)
        })
    });
    answer.unwrap_or_else(|error| {
        eprintln!("[liquidbounce] cannot look at the world: {error}");
        None
    })
}

/// The game in a world.
struct Game<'local> {
    minecraft: Minecraft<'local>,
    level: ClientLevel<'local>,
    player: LocalPlayer<'local>,
}

impl Game<'_> {
    fn read_player(&self, env: &mut Env) -> Result<world::LocalPlayer> {
        let Self {
            minecraft, player, ..
        } = self;
        let entity: &Entity = player.as_ref();
        let living: &LivingEntity = player.as_ref();
        let options = minecraft.options(env)?;
        let (attack_key, use_key) = (options.key_attack(env)?, options.key_use(env)?);
        let (position, last_position) = (entity.position(env)?, entity.old_position(env)?);
        let hitbox = entity.get_bounding_box(env)?;
        let velocity = entity.get_delta_movement(env)?;
        let (range, speed) = (
            Attributes::entity_interaction_range(env)?,
            Attributes::attack_speed(env)?,
        );
        let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
        Ok(world::LocalPlayer {
            id: entity.get_id(env)?,
            view: player_view(env, player)?,
            position: dvec3(env, &position)?,
            last_position: dvec3(env, &last_position)?,
            hitbox: read_box(env, &hitbox)?,
            velocity: dvec3(env, &velocity)?,
            dead: living.is_dead_or_dying(env)?,
            spectator: entity.is_spectator(env)?,

            on_ground: entity.on_ground(env)?,
            in_water: entity.is_in_water(env)?,
            in_vehicle: entity.is_passenger(env)?,
            collides_horizontally: entity.horizontal_collision(env)?,
            sprinting: entity.is_sprinting(env)?,
            gliding: living.is_fall_flying(env)?,
            jumping: living.jumping(env)?,
            fall_distance: entity.fall_distance(env)?,
            can_crit: self.can_crit(env)?,

            entity_range: living.get_attribute_value(env, &range)?,
            weapon: env.with_local_frame(64, |env| self.weapon(env))?,
            attack_delay: AsRef::<Player>::as_ref(player)
                .get_current_item_attack_strength_delay(env)?,
            has_cooldown: living.get_attribute_value(env, &speed)? < NO_COOLDOWN_SPEED,
            miss_time: unsigned(minecraft.miss_time(env)?),
            crosshair: self.crosshair(env)?,
            breaking: minecraft.game_mode(env)?.is_destroying(env)?,

            uses_item: living.is_using_item(env)?,
            blocking: living.is_blocking(env)?,
            blocking_hand: self.blocking_hand(env)?,
            selected_slot: inventory.get_selected_slot(env)?.try_into().unwrap_or(0),

            attack_key: is_held(env, &attack_key)?,
            use_key: is_held(env, &use_key)?,
            inventory_open: is_inventory_open(env, minecraft)?,
            chest_open: is_chest_open(env, minecraft)?,
        })
    }

    /// Whether the player could deal a critical hit in the air.
    fn can_crit(&self, env: &mut Env) -> Result<bool> {
        let entity: &Entity = self.player.as_ref();
        let living: &LivingEntity = self.player.as_ref();
        if entity.is_in_liquid(env)?
            || entity.is_passenger(env)?
            || living.on_climbable(env)?
            || entity.is_no_gravity(env)?
            || self.player.is_hands_busy(env)?
            || AsRef::<Player>::as_ref(&self.player)
                .get_abilities(env)?
                .flying(env)?
        {
            return Ok(false);
        }
        let effects = [
            MobEffects::levitation(env)?,
            MobEffects::blindness(env)?,
            MobEffects::slow_falling(env)?,
        ];
        for effect in &effects {
            if living.has_effect(env, effect)? {
                return Ok(false);
            }
        }
        Ok(!self.is_in_cobweb(env)?)
    }

    fn is_in_cobweb(&self, env: &mut Env) -> Result<bool> {
        let hitbox = AsRef::<Entity>::as_ref(&self.player).get_bounding_box(env)?;
        let hitbox = read_box(env, &hitbox)?;
        let (min, max) = (hitbox.min.floor().as_ivec3(), hitbox.max.floor().as_ivec3());
        for x in min.x..=max.x {
            for y in min.y..=max.y {
                for z in min.z..=max.z {
                    let is_web = env.with_local_frame(8, |env| {
                        let position = BlockPos::new(env, x, y, z)?;
                        let level: &Level = self.level.as_ref();
                        let state = level.get_block_state(env, &position)?;
                        let state: &BlockBehaviour_BlockStateBase = state.as_ref();
                        let block = state.get_block(env)?;
                        Ok::<_, Error>(env.as_cast::<WebBlock>(&block).is_ok())
                    })?;
                    if is_web {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    fn weapon(&self, env: &mut Env) -> Result<Weapon> {
        let living: &LivingEntity = self.player.as_ref();
        let player: &Player = self.player.as_ref();
        let stack = living.get_main_hand_item(env)?;
        let components: &DataComponentHolder = stack.as_ref();
        let charge = DataComponents::minimum_attack_charge(env)?;
        let knockback = Enchantments::knockback(env)?;
        let features = self.level.enabled_features(env)?;
        let range = living.get_attack_range_with(env, &stack)?;
        Ok(Weapon {
            kind: weapon_kind(env, &stack)?,
            empty: stack.is_empty(env)?,
            has_knockback: enchantment_level(env, &stack, &knockback)? > 0,
            has_custom_name: !stack.get_custom_name(env)?.is_null(),
            usable: stack.is_item_enabled(env, &features)?
                && !player.cannot_attack_with_item(env, &stack, 0)?,
            needs_charge: components.has(env, &charge)?,
            smashes: MaceItem::can_smash_attack(env, living)?,
            blocks: blocks(env, &stack)?,
            range: AttackRange {
                min: range.effective_min_range(env, &self.player)?.into(),
                max: range.effective_max_range(env, &self.player)?.into(),
                margin: range.hitbox_margin(env)?.into(),
            },
        })
    }

    /// The first hand with an item that blocks and can be used now.
    fn blocking_hand(&self, env: &mut Env) -> Result<Option<Hand>> {
        let living: &LivingEntity = self.player.as_ref();
        let cooldowns = AsRef::<Player>::as_ref(&self.player).get_cooldowns(env)?;
        let features = self.level.enabled_features(env)?;
        for hand in [Hand::Main, Hand::Off] {
            let stack = interaction_hand(env, hand)?;
            let stack = living.get_item_in_hand(env, &stack)?;
            if blocks(env, &stack)?
                && stack.is_item_enabled(env, &features)?
                && !cooldowns.is_on_cooldown(env, &stack)?
            {
                return Ok(Some(hand));
            }
        }
        Ok(None)
    }

    fn crosshair(&self, env: &mut Env) -> Result<Crosshair> {
        let hit = self.minecraft.hit_result(env)?;
        if hit.is_null() {
            return Ok(Crosshair::Unknown);
        }
        if is_miss(env, &hit)? {
            return Ok(Crosshair::Miss);
        }
        let Ok(hit) = env.cast_local::<BlockHitResult>(hit) else {
            return Ok(Crosshair::Entity);
        };
        let position = hit.get_block_pos(env)?;
        let state = AsRef::<Level>::as_ref(&self.level).get_block_state(env, &position)?;
        let state: &BlockBehaviour_BlockStateBase = state.as_ref();
        Ok(if state.is_air(env)? {
            Crosshair::Unknown
        } else {
            Crosshair::Block
        })
    }

    fn entities_within(&self, env: &mut Env, distance: f64) -> Result<Vec<world::Entity>> {
        let player: &Entity = self.player.as_ref();
        let eyes = player.get_eye_position(env)?;
        let eyes = dvec3(env, &eyes)?;
        let area = Aabb {
            min: eyes - distance,
            max: eyes + distance,
        };
        let area = write_box(env, &area)?;
        let filter = EntitySelector::no_spectators(env)?;
        let level: &Level = self.level.as_ref();
        let found = level.get_entities_entity_aabb_predicate(env, player, &area, &filter)?;
        let found = env.cast_local::<JavaList>(found)?;
        let scores = HealthScores::find(env, &self.level)?;
        let mut entities = Vec::new();
        for index in 0..found.size(env)? {
            entities.extend(env.with_local_frame(64, |env| {
                let entity = found.get(env, index)?;
                let entity = env.cast_local::<Entity>(entity)?;
                let hitbox = entity.get_bounding_box(env)?;
                let hitbox = read_box(env, &hitbox)?;
                if hitbox.distance_squared(eyes) > distance * distance {
                    return Ok(None);
                }
                self.read_entity(env, &entity, hitbox, scores.as_ref())
                    .map(Some)
            })?);
        }
        Ok(entities)
    }

    fn read_entity(
        &self,
        env: &mut Env,
        entity: &Entity,
        hitbox: Aabb,
        scores: Option<&HealthScores>,
    ) -> Result<world::Entity> {
        let (position, last_position) = (entity.position(env)?, entity.old_position(env)?);
        let eyes = entity.get_eye_position(env)?;
        let vehicle = entity.get_root_vehicle(env)?;
        let own_vehicle = AsRef::<Entity>::as_ref(&self.player).get_root_vehicle(env)?;
        let mut read = world::Entity {
            id: entity.get_id(env)?,
            status: entity_status(env, entity, &self.player)?,
            position: dvec3(env, &position)?,
            last_position: dvec3(env, &last_position)?,
            eyes: dvec3(env, &eyes)?,
            rotation: Rotation::new(entity.get_y_rot(env)?, entity.get_x_rot(env)?),
            hitbox,
            pickable: entity.is_pickable(env)?,
            pickable_from_inside: entity.can_be_picked_from_inside(env)?,
            shares_vehicle: env.is_same_object(&vehicle, &own_vehicle)?,
            age: unsigned(entity.tick_count(env)?),
            ..Default::default()
        };
        if let Ok(living) = env.as_cast::<LivingEntity>(entity) {
            read.health = living.get_health(env)?;
            read.max_health = living.get_max_health(env)?;
            read.absorption = living.get_absorption_amount(env)?;
            read.hurt_time = unsigned(living.hurt_time(env)?);
            if let Some(scores) = scores
                && let Some(health) = scores.of(env, entity)?
            {
                read.health = health;
            }
        }
        Ok(read)
    }

    /// Whether what the entity holds up stops a hit of the player, like
    /// `LivingEntity.applyItemBlocking`.
    fn blocks_hits(&self, env: &mut Env, target: &LivingEntity) -> Result<bool> {
        let stack = target.get_item_blocking_with(env)?;
        if stack.is_null() {
            return Ok(false);
        }
        let blocks_attacks = DataComponents::blocks_attacks(env)?;
        let shield = AsRef::<DataComponentGetter>::as_ref(&stack).get2(env, &blocks_attacks)?;
        let shield = env.cast_local::<BlocksAttacks>(shield)?;
        let level: &Level = self.level.as_ref();
        let hit = level
            .damage_sources(env)?
            .player_attack(env, AsRef::<Player>::as_ref(&self.player))?;
        let bypassed_by = shield.bypassed_by(env)?;
        let bypassed_by = env.cast_local::<JavaOptional>(bypassed_by)?;
        let bypassed_by = bypassed_by.or_else(env, JObject::null())?;
        if !bypassed_by.is_null() {
            let bypassed_by = env.cast_local::<HolderSet>(bypassed_by)?;
            let kind = hit.type_holder(env)?;
            if bypassed_by.contains(env, &kind)? {
                return Ok(false);
            }
        }
        let entity: &Entity = target.as_ref();
        let (own, other) = (
            AsRef::<Entity>::as_ref(&self.player).position(env)?,
            entity.position(env)?,
        );
        let towards = (dvec3(env, &own)? - dvec3(env, &other)?).with_y(0.0);
        let looks = Rotation::new(entity.get_y_head_rot(env)?, 0.0).direction_vector();
        let angle = towards.normalize_or_zero().dot(looks).clamp(-1.0, 1.0);
        Ok(shield.resolve_blocked_damage(env, &hit, 1.0, angle.acos())? > 0.0)
    }
}

/// Where a server shows the health of players, if it does so under their names. It may
/// send another one to the game itself.
struct HealthScores<'local> {
    scoreboard: Scoreboard<'local>,
    objective: Objective<'local>,
}

impl<'local> HealthScores<'local> {
    fn find(env: &mut Env<'local>, level: &ClientLevel) -> Result<Option<Self>> {
        let scoreboard = level.get_scoreboard(env)?;
        let slot = DisplaySlot::below_name(env)?;
        let objective = scoreboard.get_display_objective(env, &slot)?;
        if objective.is_null() {
            return Ok(None);
        }
        let name = objective
            .get_display_name(env)?
            .get_string(env)?
            .to_string();
        let is_health = HEALTH_NAMES.iter().any(|known| name.contains(known));
        Ok(is_health.then_some(Self {
            scoreboard,
            objective,
        }))
    }

    fn of(&self, env: &mut Env, entity: &Entity) -> Result<Option<f32>> {
        let holder: &ScoreHolder = entity.as_ref();
        let score = self
            .scoreboard
            .get_player_score_info(env, holder, &self.objective)?;
        Ok(if score.is_null() {
            None
        } else {
            Some(score.value(env)? as f32)
        })
    }
}

fn weapon_kind(env: &mut Env, stack: &ItemStack) -> Result<WeaponKind> {
    let (swords, axes) = (ItemTags::swords(env)?, ItemTags::axes(env)?);
    let item = stack.get_item(env)?;
    let stack: &TypedInstance = stack.as_ref();
    Ok(if stack.is_tag_key(env, &swords)? {
        WeaponKind::Sword
    } else if stack.is_tag_key(env, &axes)? {
        WeaponKind::Axe
    } else if env.as_cast::<MaceItem>(&item).is_ok() {
        WeaponKind::Mace
    } else {
        WeaponKind::Other
    })
}

/// Whether using the item blocks hits.
pub fn blocks(env: &mut Env, stack: &ItemStack) -> Result<bool> {
    let animation = stack.get_use_animation(env)?;
    let block = ItemUseAnimation::block(env)?;
    Ok(env.is_same_object(&animation, &block)?)
}

pub fn interaction_hand<'local>(
    env: &mut Env<'local>,
    hand: Hand,
) -> Result<InteractionHand<'local>> {
    Ok(match hand {
        Hand::Main => InteractionHand::main_hand(env)?,
        Hand::Off => InteractionHand::off_hand(env)?,
    })
}

pub fn is_miss(env: &mut Env, hit: &HitResult) -> Result<bool> {
    let (kind, miss) = (hit.get_type(env)?, HitResult_Type::miss(env)?);
    Ok(env.is_same_object(&kind, &miss)?)
}

fn read_box(env: &mut Env, aabb: &AABB) -> Result<Aabb> {
    Ok(Aabb {
        min: DVec3::new(aabb.min_x(env)?, aabb.min_y(env)?, aabb.min_z(env)?),
        max: DVec3::new(aabb.max_x(env)?, aabb.max_y(env)?, aabb.max_z(env)?),
    })
}

fn write_box<'local>(env: &mut Env<'local>, aabb: &Aabb) -> Result<AABB<'local>> {
    let Aabb { min, max } = aabb;
    Ok(AABB::new_double_double_double_double_double_double(
        env, min.x, min.y, min.z, max.x, max.y, max.z,
    )?)
}
