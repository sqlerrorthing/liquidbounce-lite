//! [`Entity`].

use bindings::java::{JavaOptional, java};
use bindings::net::minecraft::client::Minecraft;
use bindings::net::minecraft::client::multiplayer::ClientLevel;
use bindings::net::minecraft::core::HolderSet;
use bindings::net::minecraft::core::component::{DataComponentGetter, DataComponents};
use bindings::net::minecraft::world::entity::ambient::Bat;
use bindings::net::minecraft::world::entity::animal::allay::Allay;
use bindings::net::minecraft::world::entity::animal::fish::WaterAnimal;
use bindings::net::minecraft::world::entity::decoration::ArmorStand;
use bindings::net::minecraft::world::entity::monster::Enemy;
use bindings::net::minecraft::world::entity::player::Player;
use bindings::net::minecraft::world::entity::{
    self as game, AgeableMob, Attackable, EntityType, LivingEntity, MobCategory, NeutralMob,
};
use bindings::net::minecraft::world::item::component::BlocksAttacks;
use bindings::net::minecraft::world::scores::{DisplaySlot, Objective, ScoreHolder, Scoreboard};
use bindings::{Env, FromJava, IntoJava, JavaObject, Result, java_object};
use patchit::jni::objects::JObject;
use patchit::jni::refs::Reference;

use super::effect::effects;
use super::{Effect, HeldItem, simulation};
use crate::item::ArmorSlot;
use crate::target::TargetCategory;
use crate::{Aabb, DVec3, Rotation};

/// What a server calls the score under the names of players if it is their health.
const HEALTH_NAMES: [&str; 5] = ["❤", "HP", "Health", "Здоровья", "Здоровье"];

/// Any entity, the player too.
#[java_object(game::Entity)]
pub struct Entity;

#[java_object]
impl Entity {
    pub fn id(&self) -> i32 {
        self.get_id()
    }

    /// The name of a player, and the UUID of anything else.
    pub fn name(&self) -> String {
        self.get_scoreboard_name()
    }

    /// The name that others see: for what is no player that of its type, or the one it was
    /// given.
    pub fn display_name(&self) -> String {
        self.get_name().get_string()
    }

    /// The identifier of its type, like `minecraft:cow`.
    pub fn kind(&self) -> String {
        EntityType::get_key(&self.get_type()).to_string()
    }

    /// Between the feet.
    pub fn position(&self) -> DVec3 {
        self.position()
    }

    /// Where it was a tick ago.
    pub fn last_position(&self) -> DVec3 {
        self.old_position()
    }

    pub fn eyes(&self) -> DVec3 {
        self.get_eye_position()
    }

    pub fn yaw(&self) -> f32 {
        self.get_y_rot()
    }

    pub fn pitch(&self) -> f32 {
        self.get_x_rot()
    }

    pub fn hitbox(&self) -> Aabb {
        self.get_bounding_box()
    }

    /// Blocks per tick.
    pub fn velocity(&self) -> DVec3 {
        self.get_delta_movement()
    }

    /// How many ticks it has existed for.
    pub fn age(&self) -> u32 {
        self.tick_count()
    }

    pub fn is_on_ground(&self) -> bool {
        self.on_ground()
    }

    pub fn is_in_water(&self) -> bool {
        self.is_in_water()
    }

    /// Whether it swims with its whole body, not just stands or floats in the water.
    pub fn is_swimming(&self) -> bool {
        self.is_swimming()
    }

    pub fn is_in_vehicle(&self) -> bool {
        self.is_passenger()
    }

    pub fn is_sprinting(&self) -> bool {
        self.is_sprinting()
    }

    pub fn is_spectator(&self) -> bool {
        self.is_spectator()
    }

    /// Whether a wall stopped it in the last tick.
    pub fn collides_horizontally(&self) -> bool {
        self.horizontal_collision()
    }

    pub fn fall_distance(&self) -> f64 {
        self.fall_distance()
    }

    pub fn is_alive(&self) -> bool {
        self.is_alive()
    }

    pub fn is_invisible(&self) -> bool {
        self.is_invisible()
    }

    pub fn is_living(&self) -> bool {
        self.try_to::<LivingEntity>()
    }

    pub fn is_player(&self) -> bool {
        self.try_to::<Player>()
    }

    pub fn is_sleeping(&self) -> bool {
        self.try_to::<LivingEntity>().is_sleeping()
    }

    /// The health that the game knows of. A server may [show](Self::health) another one.
    fn own_health(&self) -> f32 {
        self.try_to::<LivingEntity>().get_health()
    }

    pub fn max_health(&self) -> f32 {
        self.try_to::<LivingEntity>().get_max_health()
    }

    /// Health that hits take first, and that does not come back.
    pub fn absorption(&self) -> f32 {
        self.try_to::<LivingEntity>().get_absorption_amount()
    }

    /// How well its armor protects it, 20 for one made of diamond.
    pub fn armor(&self) -> u32 {
        self.try_to::<LivingEntity>().get_armor_value()
    }

    /// What it wears there, if anything.
    pub fn armor_item(&self, env: &mut Env, slot: ArmorSlot) -> Result<Option<HeldItem>> {
        let entity = self.java();
        let Some(entity) = java!(env, entity.try_to::<LivingEntity>()) else {
            return Ok(None);
        };
        let slot = slot.into_java(env)?;
        let stack = entity.get_item_by_slot(env, &slot)?;
        if stack.is_empty(env)? {
            return Ok(None);
        }
        HeldItem::new(env, &stack).map(Some)
    }

    pub fn effects(&self, env: &mut Env) -> Result<Vec<Effect>> {
        let entity = self.java();
        match java!(env, entity.try_to::<LivingEntity>()) {
            Some(entity) => effects(env, &entity),
            None => Ok(Vec::new()),
        }
    }

    /// For how many ticks it can still hold its breath.
    pub fn air(&self) -> u32 {
        self.get_air_supply()
    }

    pub fn max_air(&self) -> u32 {
        self.get_max_air_supply()
    }

    /// Counts down from 10 after a hit.
    pub fn hurt_time(&self) -> u32 {
        self.try_to::<LivingEntity>().hurt_time()
    }

    /// Whether the crosshair can be on it.
    pub fn is_pickable(&self) -> bool {
        self.is_pickable()
    }

    /// The same for someone who is inside of it.
    pub fn is_pickable_from_inside(&self) -> bool {
        self.can_be_picked_from_inside()
    }

    /// The health that the server shows under the name, if it does.
    fn shown_health(&self, env: &mut Env) -> Result<Option<f32>> {
        let level = Minecraft::get_instance(env)?.level(env)?;
        match HealthScores::find(env, &level)? {
            Some(scores) if self.is_living() => scores.of(env, self.java()),
            _ => Ok(None),
        }
    }

    /// `None` for what is no target of its own accord.
    pub fn category(&self, env: &mut Env) -> Result<Option<TargetCategory>> {
        let entity = self.java();

        let category = entity.get_type(env)?.get_category(env)?;
        let monster = MobCategory::monster(env)?;
        if env.is_same_object(&category, &monster)? {
            return Ok(Some(TargetCategory::Hostile));
        }
        let water = [
            MobCategory::water_creature(env)?,
            MobCategory::underground_water_creature(env)?,
            MobCategory::water_ambient(env)?,
            MobCategory::axolotls(env)?,
        ];
        for known in &water {
            if env.is_same_object(&category, known)? {
                return Ok(Some(TargetCategory::WaterCreature));
            }
        }
        Ok(if is::<Player>(env, entity)? {
            Some(TargetCategory::Players)
        } else if is::<ArmorStand>(env, entity)? {
            Some(TargetCategory::ArmorStand)
        } else if is::<Enemy>(env, entity)? {
            Some(TargetCategory::Hostile)
        } else if is::<WaterAnimal>(env, entity)? {
            Some(TargetCategory::WaterCreature)
        } else if is::<AgeableMob>(env, entity)?
            || is::<Bat>(env, entity)?
            || is::<Allay>(env, entity)?
        {
            Some(TargetCategory::Passive)
        } else if is::<NeutralMob>(env, entity)? {
            Some(TargetCategory::Angerable)
        } else {
            None
        })
    }

    /// Whether this is the local player, or what the player rides on.
    pub fn is_own(&self, env: &mut Env) -> Result<bool> {
        let player = Minecraft::get_instance(env)?.player(env)?;
        Ok(env.is_same_object(self.java(), &player)?
            || self.java().has_passenger_entity(env, &player)?)
    }

    /// Whether it rides on what the player rides on.
    pub fn shares_vehicle(&self, env: &mut Env) -> Result<bool> {
        let player = Minecraft::get_instance(env)?.player(env)?;
        let (own, other) = (
            player.get_root_vehicle(env)?,
            self.java().get_root_vehicle(env)?,
        );
        Ok(env.is_same_object(&own, &other)?)
    }

    /// Whether the game lets players attack it, where it is.
    pub fn is_attackable(&self, env: &mut Env) -> Result<bool> {
        let level = Minecraft::get_instance(env)?.level(env)?;
        let position = self.java().block_position(env)?;
        Ok(is::<Attackable>(env, self.java())?
            && level
                .get_world_border(env)?
                .is_within_bounds_block_pos(env, &position)?)
    }

    /// Where it probably is `ticks` ticks from now.
    pub fn position_in(&self, env: &mut Env, ticks: u32) -> Result<Option<DVec3>> {
        simulation::position_in(env, self.java(), ticks).map(Some)
    }

    /// Whether it holds a shield (or something like it) against the player's hits, like
    /// `LivingEntity.applyItemBlocking`.
    pub fn blocks_hits(&self, env: &mut Env) -> Result<bool> {
        let target = self.java();
        let Some(target) = java!(env, target.try_to::<LivingEntity>()) else {
            return Ok(false);
        };
        let stack = target.get_item_blocking_with(env)?;
        if stack.is_null() {
            return Ok(false);
        }
        let player = Minecraft::get_instance(env)?.player(env)?;
        let blocks_attacks = DataComponents::blocks_attacks(env)?;
        let shield = AsRef::<DataComponentGetter>::as_ref(&stack).get2(env, &blocks_attacks)?;
        let shield = env.cast_local::<BlocksAttacks>(shield)?;
        let hit = player.damage_sources(env)?.player_attack(env, &player)?;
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
        let position = player.position(env)?;
        let position = DVec3::from_java(env, position)?;
        let towards = (position - self.position()).with_y(0.0);
        let looks = Rotation::new(target.get_y_head_rot(env)?, 0.0).direction_vector();
        let angle = towards.normalize_or_zero().dot(looks).clamp(-1.0, 1.0);
        Ok(shield.resolve_blocked_damage(env, &hit, 1.0, angle.acos())? > 0.0)
    }
}

impl Entity {
    pub fn rotation(&self) -> Rotation {
        Rotation::new(self.yaw(), self.pitch())
    }

    /// Where the game shows it between two ticks.
    pub fn position_at(&self, partial_ticks: f32) -> DVec3 {
        let position = self.position();
        if self.age() == 0 {
            return position;
        }
        self.last_position().lerp(position, partial_ticks.into())
    }

    pub fn height(&self) -> f64 {
        self.hitbox().size().y
    }

    /// What the server shows, if that is something else than the game's health.
    pub fn health(&self) -> f32 {
        self.shown_health().unwrap_or_else(|| self.own_health())
    }
}

/// Whether an object of the game is a `T`.
fn is<T: Reference>(env: &mut Env, object: &game::Entity) -> Result<bool> {
    Ok(!object.is_null() && env.as_cast::<T>(object).is_ok())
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

    fn of(&self, env: &mut Env, entity: &game::Entity) -> Result<Option<f32>> {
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
