//! Moves copies of players through the world, to find out where they will be. A port of
//! Minecraft-Agent's `SimulatedPlayer`, which LiquidBounce uses.
//!
//! A copy is a player of a class of our own that is never added to the world. The game
//! moves it like any other entity. What `LocalPlayer` does on top of that, like sprinting
//! and crouching, comes from a mixin, `SimulatedPlayerMixin`: a `LocalPlayer` itself cannot
//! tick without telling the server.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy};
use patchit::jni::objects::JClass;
use patchit::jni::{JValue, jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Env, Error, Result};

use bindings::java::{JavaList, define_class, java};
use bindings::net::minecraft::client::player::LocalPlayer;
use bindings::net::minecraft::core::component::{DataComponentHolder, DataComponents};
use bindings::net::minecraft::world::effect::MobEffectInstance;
use bindings::net::minecraft::world::entity::ai::attributes::Attributes;
use bindings::net::minecraft::world::entity::player::Player;
use bindings::net::minecraft::world::entity::{Entity, EquipmentSlot, LivingEntity, Pose};
use bindings::net::minecraft::world::item::component::UseEffects;
use bindings::net::minecraft::world::phys::Vec3;
use bindings::{FromJava, IntoJava};

use crate::{DVec3, DirectionalInput, MovementKeys, Rotation, Vec2};

/// How many ticks ahead a player is moved at most.
const MAX_FORECAST: u32 = 30;
/// Blocks per tick: slower players hold no key.
const MOVING_SPEED: f64 = 0.05;
/// Blocks per tick: faster players sprint.
const SPRINTING_SPEED: f64 = 0.121;
/// What is left of the keys in a tick, see `LocalPlayer.modifyInput`.
const INPUT_FRICTION: f32 = 0.98;
/// A wall that is this close (in radians) to where the player wants to go does not stop
/// its sprint, see `LocalPlayer.isHorizontalCollisionMinor`.
const MINOR_COLLISION_ANGLE: f64 = 0.139_626_34;
/// Shorter movements have no direction to compare.
const MINOR_COLLISION_LENGTH_SQUARED: f64 = 1.0e-5;

/// What moves a copy, besides the state of the player itself.
#[derive(Debug, Clone, Copy, Default)]
struct Controls {
    keys: MovementKeys,
    sprint: bool,
    /// Whether the player sneaked in the tick before, which decides whether it crouches.
    was_sneaking: bool,
    /// What the item in use leaves of the speed.
    use_speed: Option<f32>,
    /// Whether the item in use prevents a sprint.
    use_stops_sprint: bool,
    sneaking_speed: f32,
}

thread_local! {
    /// What moves the copy that ticks right now.
    static TICKING: Cell<Option<Controls>> = const { Cell::new(None) };

    static CLASS: OnceCell<Global<JClass<'static>>> = const { OnceCell::new() };

    /// Where players go from here, by the ids of the entities. Forgotten in every tick.
    static FORECASTS: RefCell<HashMap<i32, Forecast>> = RefCell::default();
}

/// Whether a copy ticks right now. Blocks react to it as to every player, but must not
/// change the world for it, nor show anything.
pub fn is_ticking() -> bool {
    TICKING.get().is_some()
}

/// Called when the players move on.
pub fn forget() {
    FORECASTS.take();
}

/// Where an entity probably is some ticks from now: a player goes on with the keys it
/// seems to hold, everything else with its speed.
pub fn position_in(env: &mut Env, entity: &Entity, ticks: u32) -> Result<DVec3> {
    let position = entity.position(env)?;
    let position = DVec3::from_java(env, &position)?;
    if !env.as_cast::<Player>(entity).is_ok() {
        let last_position = entity.old_position(env)?;
        let speed = position - DVec3::from_java(env, &last_position)?;
        return Ok(position + speed * f64::from(ticks));
    }
    let id = entity.get_id(env)?;
    // Not borrowed while the game runs, and gone if it throws.
    let known = FORECASTS.with_borrow_mut(|forecasts| forecasts.remove(&id));
    let mut forecast = match known {
        Some(forecast) => forecast,
        None => env.with_local_frame(64, |env| {
            let player = java!(env, entity.to::<Player>());
            Forecast::new(env, &player, position)
        })?,
    };
    let ticks = ticks.min(MAX_FORECAST) as usize;
    while forecast.positions.len() <= ticks {
        env.with_local_frame(32, |env| forecast.advance(env))?;
    }
    let position = forecast.positions[ticks];
    FORECASTS.with_borrow_mut(|forecasts| forecasts.insert(id, forecast));
    Ok(position)
}

/// After how many ticks the player is on the ground, if it goes on with its keys but does
/// not jump, and `motion` is its speed now.
pub fn landing(
    env: &mut Env,
    player: &LocalPlayer,
    motion: DVec3,
    ticks: u32,
) -> Result<Option<u32>> {
    let input = player.input(env)?.key_presses(env)?;
    let entity: &Entity = player.as_ref();
    let keys = MovementKeys {
        input: DirectionalInput::from_java(env, &input)?,
        jump: false,
        sneak: entity.is_shift_key_down(env)?,
    };
    let sprint = entity.is_sprinting(env)? || input.sprint(env)?;
    let mut copy = Copied::new(env, player.as_ref(), keys, sprint, motion)?;
    for tick in 0..ticks {
        let on_ground = env.with_local_frame(32, |env| {
            copy.tick(env)?;
            Ok::<_, Error>(AsRef::<Entity>::as_ref(&copy.player).on_ground(env)?)
        })?;
        if on_ground {
            return Ok(Some(tick));
        }
    }
    Ok(None)
}

/// The next ticks of a player, found out one by one when someone asks for them.
struct Forecast {
    player: Global<Player<'static>>,
    controls: Controls,
    /// The first is where the player is now.
    positions: Vec<DVec3>,
}

impl Forecast {
    /// The keys of other players are not known: they are what moved it in the last tick.
    fn new(env: &mut Env, player: &Player, position: DVec3) -> Result<Self> {
        let entity: &Entity = player.as_ref();
        let last_position = DVec3::new(entity.xo(env)?, entity.yo(env)?, entity.zo(env)?);
        let motion = position - last_position;
        let speed = motion.x.hypot(motion.z);
        let input = if speed > MOVING_SPEED {
            let towards = Rotation::looking_at(motion.with_y(0.0), DVec3::ZERO);
            let looks = Rotation::new(entity.get_y_rot(env)?, 0.0);
            DirectionalInput::default().towards(looks.delta_to(towards).yaw)
        } else {
            DirectionalInput::default()
        };
        let keys = MovementKeys {
            input,
            jump: !entity.on_ground(env)?,
            sneak: entity.is_shift_key_down(env)?,
        };
        let copy = Copied::new(env, player, keys, speed >= SPRINTING_SPEED, motion)?;
        Ok(Self {
            player: env.new_global_ref(&copy.player)?,
            controls: copy.controls,
            positions: vec![position],
        })
    }

    fn advance(&mut self, env: &mut Env) -> Result<()> {
        let mut copy = Copied {
            player: env.new_local_ref(&self.player)?,
            controls: self.controls,
        };
        copy.tick(env)?;
        self.controls = copy.controls;
        let position = AsRef::<Entity>::as_ref(&copy.player).position(env)?;
        self.positions.push(DVec3::from_java(env, &position)?);
        Ok(())
    }
}

/// A copy of a player.
struct Copied<'local> {
    player: Player<'local>,
    controls: Controls,
}

impl<'local> Copied<'local> {
    fn new(
        env: &mut Env<'local>,
        source: &Player,
        keys: MovementKeys,
        sprint: bool,
        motion: DVec3,
    ) -> Result<Self> {
        let from: &Entity = source.as_ref();
        let level = from.level(env)?;
        let profile = source.get_game_profile(env)?;
        let class = player_class(env)?;
        let player = env.new_object(
            class,
            jni_sig!(
                jni = patchit::jni,
                "(Lnet/minecraft/world/level/Level;Lcom/mojang/authlib/GameProfile;)V"
            ),
            &[JValue::Object(&level), JValue::Object(&profile)],
        )?;
        let mode = source.game_mode(env)?;
        env.set_field(
            &player,
            jni_str!(jni = patchit::jni, "gameMode"),
            jni_sig!(jni = patchit::jni, "Lnet/minecraft/world/level/GameType;"),
            JValue::Object(&mode),
        )?;
        env.set_field(
            &player,
            jni_str!(jni = patchit::jni, "sneaking"),
            jni_sig!(jni = patchit::jni, "Z"),
            JValue::Bool(keys.sneak),
        )?;
        let is_crouching = from.is_crouching(env)?;
        let player = env.cast_local::<Player>(player)?;
        set_crouching(env, &player, is_crouching)?;
        copy_attributes(env, source, &player)?;
        copy_abilities(env, source, &player)?;
        copy_movement(env, source, &player)?;
        let motion = motion.into_java(env)?;
        AsRef::<Entity>::as_ref(&player).set_delta_movement_vec3(env, &motion)?;

        let sneaking_speed = Attributes::sneaking_speed(env)?;
        let sneaking_speed =
            AsRef::<LivingEntity>::as_ref(&player).get_attribute_value(env, &sneaking_speed)?;
        let mut controls = Controls {
            keys,
            sprint,
            was_sneaking: from.is_shift_key_down(env)?,
            sneaking_speed: sneaking_speed as f32,
            ..Controls::default()
        };
        if let Some(effects) = use_effects(env, source)? {
            controls.use_speed = Some(effects.speed_multiplier(env)?);
            controls.use_stops_sprint = !effects.can_sprint(env)?;
        }
        Ok(Self { player, controls })
    }

    fn tick(&mut self, env: &mut Env) -> Result<()> {
        let outer = TICKING.replace(Some(self.controls));
        let ticked = AsRef::<Entity>::as_ref(&self.player)
            .common_tick(env)
            .and_then(|()| self.player.tick(env));
        if let Some(controls) = TICKING.replace(outer) {
            self.controls = controls;
        }
        ticked?;
        self.remove_expired_effects(env)
    }

    /// The server removes them, which it does not for a copy.
    fn remove_expired_effects(&self, env: &mut Env) -> Result<()> {
        let living: &LivingEntity = self.player.as_ref();
        let effects = living.get_active_effects(env)?;
        let effects = JavaList::copy_of(env, effects)?;
        for index in 0..effects.size(env)? {
            let effect = effects.get(env, index)?;
            let effect = env.cast_local::<MobEffectInstance>(effect)?;
            if !effect.is_infinite_duration(env)? && effect.get_duration(env)? <= 0 {
                let kind = effect.get_effect(env)?;
                living.remove_effect(env, &kind)?;
            }
        }
        Ok(())
    }
}

/// How the item that a player uses changes its movement.
fn use_effects<'local>(
    env: &mut Env<'local>,
    player: &Player,
) -> Result<Option<UseEffects<'local>>> {
    let living: &LivingEntity = player.as_ref();
    if !living.is_using_item(env)? || AsRef::<Entity>::as_ref(player).is_passenger(env)? {
        return Ok(None);
    }
    let stack = living.get_use_item(env)?;
    let (kind, default) = (DataComponents::use_effects(env)?, UseEffects::default(env)?);
    let effects = AsRef::<DataComponentHolder>::as_ref(&stack).get_or_default(
        env,
        &kind,
        AsRef::<JObject>::as_ref(&default),
    )?;
    Ok(Some(env.cast_local::<UseEffects>(effects)?))
}

/// Attributes, effects and equipment.
fn copy_attributes(env: &mut Env, source: &Player, player: &Player) -> Result<()> {
    let from: &LivingEntity = source.as_ref();
    let to: &LivingEntity = player.as_ref();
    let attributes = from.get_attributes(env)?;
    to.get_attributes(env)?
        .assign_all_values(env, &attributes)?;
    let effects = from.get_active_effects(env)?;
    let effects = JavaList::copy_of(env, effects)?;
    for index in 0..effects.size(env)? {
        let effect = effects.get(env, index)?;
        let effect = env.cast_local::<MobEffectInstance>(effect)?;
        let effect = MobEffectInstance::new_mob_effect_instance(env, &effect)?;
        to.add_effect_mob_effect_instance(env, &effect)?;
    }
    let equipment = to.equipment(env)?;
    let slots = EquipmentSlot::values_field(env)?;
    let slots = env.cast_local::<JavaList>(slots)?;
    for index in 0..slots.size(env)? {
        let slot = slots.get(env, index)?;
        let slot = env.cast_local::<EquipmentSlot>(slot)?;
        let stack = from.get_item_by_slot(env, &slot)?.copy(env)?;
        equipment.set(env, &slot, &stack)?;
    }
    Ok(())
}

fn copy_abilities(env: &mut Env, source: &Player, player: &Player) -> Result<()> {
    let (from, to) = (source.get_abilities(env)?, player.get_abilities(env)?);
    let flying = from.flying(env)?;
    to.set_flying(env, flying)?;
    let may_fly = from.mayfly(env)?;
    to.set_mayfly(env, may_fly)?;
    let speed = from.get_flying_speed(env)?;
    to.set_flying_speed(env, speed)?;
    let food = source.get_food_data(env)?.get_food_level(env)?;
    player.get_food_data(env)?.set_food_level(env, food)?;
    Ok(())
}

/// Where the player is and what it does there.
fn copy_movement(env: &mut Env, source: &Player, player: &Player) -> Result<()> {
    let from: &Entity = source.as_ref();
    let to: &Entity = player.as_ref();
    let pose = from.get_pose(env)?;
    to.set_pose(env, &pose)?;
    let position = from.position(env)?;
    to.set_pos_vec3(env, &position)?;
    let last_position = from.old_position(env)?;
    let (last_yaw, last_pitch) = (from.y_rot_o(env)?, from.x_rot_o(env)?);
    to.set_old_pos_and_rot_vec3_float_float(env, &last_position, last_yaw, last_pitch)?;
    let (yaw, pitch) = (from.get_y_rot(env)?, from.get_x_rot(env)?);
    to.set_y_rot(env, yaw)?;
    to.set_x_rot(env, pitch)?;

    let on_ground = from.on_ground(env)?;
    to.set_on_ground(env, on_ground)?;
    let support = from.main_supporting_block_pos(env)?;
    to.set_main_supporting_block_pos(env, &support)?;
    let collides = from.horizontal_collision(env)?;
    to.set_horizontal_collision(env, collides)?;
    let collides = from.vertical_collision(env)?;
    to.set_vertical_collision(env, collides)?;
    let collides = from.vertical_collision_below(env)?;
    to.set_vertical_collision_below(env, collides)?;
    let collides = from.minor_horizontal_collision(env)?;
    to.set_minor_horizontal_collision(env, collides)?;
    let fallen = from.fall_distance(env)?;
    to.set_fall_distance(env, fallen)?;
    let stuck = from.stuck_speed_multiplier(env)?;
    to.set_stuck_speed_multiplier(env, &stuck)?;
    let in_snow = from.is_in_powder_snow(env)?;
    to.set_is_in_powder_snow(env, in_snow)?;
    let in_snow = from.was_in_powder_snow(env)?;
    to.set_was_in_powder_snow(env, in_snow)?;

    let from: &LivingEntity = source.as_ref();
    let delay = from.no_jump_delay(env)?;
    AsRef::<LivingEntity>::as_ref(player).set_no_jump_delay(env, delay)?;
    let gliding = from.is_fall_flying(env)?;

    let from: &Entity = source.as_ref();
    to.set_first_tick(env, false)?;
    to.fluid_interaction(env)?.update(env, to, true)?;
    let in_water = from.is_in_water(env)?;
    to.set_was_touching_water(env, in_water)?;
    let under_water = from.is_under_water(env)?;
    player.set_was_underwater(env, under_water)?;
    let swimming = from.is_swimming(env)?;
    to.set_swimming(env, swimming)?;
    let sprinting = from.is_sprinting(env)?;
    to.set_sprinting(env, sprinting)?;
    let flag = Entity::flag_fall_flying(env)?;
    to.set_shared_flag(env, flag, gliding)?;
    Ok(())
}

/// What `LocalPlayer.aiStep` does before the player moves.
pub fn before_step(env: &mut Env, player: &Player) -> Result<()> {
    let Some(controls) = TICKING.get() else {
        return Ok(());
    };
    let entity: &Entity = player.as_ref();
    let living: &LivingEntity = player.as_ref();
    let abilities = player.get_abilities(env)?;
    let flying = abilities.flying(env)?;

    let crouches = !flying
        && !entity.is_swimming(env)?
        && !entity.is_passenger(env)?
        && {
            let crouching = Pose::crouching(env)?;
            player.can_player_fit_within_blocks_and_entities_when(env, &crouching)?
        }
        && (controls.was_sneaking || !fits_standing(env, player)?);
    set_crouching(env, player, crouches)?;
    let keys = controls.keys;
    TICKING.set(Some(Controls {
        was_sneaking: keys.sneak,
        ..controls
    }));

    if controls.sprint
        && !entity.is_sprinting(env)?
        && starts_sprinting(env, player, &controls, flying)?
    {
        entity.set_sprinting(env, true)?;
    }
    if entity.is_sprinting(env)? && stops_sprinting(env, player, &controls, flying)? {
        entity.set_sprinting(env, false)?;
    }

    if keys.sneak && entity.is_in_water(env)? && living.is_affected_by_fluids(env)? {
        living.go_down_in_water(env)?;
    }
    if flying && keys.jump != keys.sneak {
        let speed = f64::from(abilities.get_flying_speed(env)?) * 3.0;
        let up = if keys.jump { speed } else { -speed };
        let motion = DVec3::new(0.0, up, 0.0).into_java(env)?;
        entity.add_delta_movement(env, &motion)?;
    }
    Ok(())
}

/// What `LocalPlayer.aiStep` does once the player has moved.
pub fn after_step(env: &mut Env, player: &Player) -> Result<()> {
    let abilities = player.get_abilities(env)?;
    let entity: &Entity = player.as_ref();
    if abilities.flying(env)? && entity.on_ground(env)? && !entity.is_spectator(env)? {
        abilities.set_flying(env, false)?;
    }
    Ok(())
}

/// Turns the keys into movement, see `LocalPlayer.applyInput`.
pub fn apply_input(env: &mut Env, player: &Player) -> Result<()> {
    let Some(controls) = TICKING.get() else {
        return Ok(());
    };
    let impulse = |positive: bool, negative: bool| f32::from(positive) - f32::from(negative);
    let MovementKeys { input, jump, .. } = controls.keys;
    let mut movement = Vec2::new(
        impulse(input.left, input.right),
        impulse(input.forwards, input.backwards),
    )
    .normalize_or_zero();
    if movement != Vec2::ZERO {
        movement *= INPUT_FRICTION * controls.use_speed.unwrap_or(1.0);
        if is_moving_slowly(env, player)? {
            movement *= controls.sneaking_speed;
        }
        movement = stretched_to_square(movement);
    }
    let living: &LivingEntity = player.as_ref();
    living.set_xxa(env, movement.x)?;
    living.set_zza(env, movement.y)?;
    living.set_jumping(env, jump)?;
    Ok(())
}

/// Lets a diagonal reach the corner of a square instead of a circle, but no further than
/// the length 1. `LocalPlayer.modifyInputSpeedForSquareMovement`.
fn stretched_to_square(movement: Vec2) -> Vec2 {
    let length = movement.length();
    if length <= 0.0 {
        return movement;
    }
    let direction = movement / length;
    let along = direction.abs();
    let slope = along.min_element() / along.max_element();
    direction * (length * (1.0 + slope * slope).sqrt()).min(1.0)
}

/// Whether the player only grazes a wall, see `LocalPlayer.isHorizontalCollisionMinor`.
pub fn is_collision_minor(env: &mut Env, player: &Player, movement: &Vec3) -> Result<bool> {
    let living: &LivingEntity = player.as_ref();
    let (side, ahead) = (f64::from(living.xxa(env)?), f64::from(living.zza(env)?));
    let yaw = AsRef::<Entity>::as_ref(player).get_y_rot(env)?;
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    let wanted = DVec3::new(side * cos - ahead * sin, 0.0, ahead * cos + side * sin);
    let moved = DVec3::from_java(env, movement)?.with_y(0.0);
    if wanted.length_squared() < MINOR_COLLISION_LENGTH_SQUARED
        || moved.length_squared() < MINOR_COLLISION_LENGTH_SQUARED
    {
        return Ok(false);
    }
    Ok(wanted.angle_between(moved) < MINOR_COLLISION_ANGLE)
}

fn fits_standing(env: &mut Env, player: &Player) -> Result<bool> {
    let standing = Pose::standing(env)?;
    Ok(AsRef::<LivingEntity>::as_ref(player).is_sleeping(env)?
        || player.can_player_fit_within_blocks_and_entities_when(env, &standing)?)
}

fn starts_sprinting(
    env: &mut Env,
    player: &Player,
    controls: &Controls,
    flying: bool,
) -> Result<bool> {
    Ok(goes_forwards(controls)
        && !controls.use_stops_sprint
        && is_sprint_possible(env, player, flying)?
        && (AsRef::<Entity>::as_ref(player).is_under_water(env)?
            || !AsRef::<LivingEntity>::as_ref(player).is_fall_flying(env)?
                && !is_moving_slowly(env, player)?))
}

fn stops_sprinting(
    env: &mut Env,
    player: &Player,
    controls: &Controls,
    flying: bool,
) -> Result<bool> {
    let entity: &Entity = player.as_ref();
    let forwards = goes_forwards(controls);
    if entity.is_swimming(env)? {
        return Ok(!is_sprint_possible(env, player, true)?
            || !entity.is_in_water(env)?
            || !forwards && !entity.on_ground(env)? && !controls.keys.sneak);
    }
    Ok(!forwards
        || controls.use_stops_sprint
        || !is_sprint_possible(env, player, flying)?
        || entity.horizontal_collision(env)? && !entity.minor_horizontal_collision(env)?)
}

fn goes_forwards(controls: &Controls) -> bool {
    let input = controls.keys.input;
    input.forwards && !input.backwards
}

fn is_sprint_possible(env: &mut Env, player: &Player, in_shallow_water: bool) -> Result<bool> {
    Ok(!player.is_mobility_restricted(env)?
        && player.has_enough_food_to_do_exhaustive_manoeuvres(env)?
        && (in_shallow_water || !AsRef::<Entity>::as_ref(player).is_in_shallow_water(env)?))
}

fn is_moving_slowly(env: &mut Env, player: &Player) -> Result<bool> {
    let entity: &Entity = player.as_ref();
    Ok(entity.is_crouching(env)? || entity.is_visually_crawling(env)?)
}

fn set_crouching(env: &mut Env, player: &Player, is_crouching: bool) -> Result<()> {
    env.set_field(
        player,
        jni_str!(jni = patchit::jni, "crouching"),
        jni_sig!(jni = patchit::jni, "Z"),
        JValue::Bool(is_crouching),
    )?;
    Ok(())
}

/// The class of the copies, made when the first one is.
fn player_class<'local>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    CLASS.with(|known| {
        if let Some(class) = known.get() {
            return Ok(env.new_local_ref(class)?);
        }
        let class = define_player(env)?;
        // Not set before: nothing in between asks for it.
        let _ = known.set(env.new_global_ref(&class)?);
        Ok(class)
    })
}

/// Makes `class SimulatedPlayer extends Player` next to the game's classes.
fn define_player<'local>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    const NAME: &str = "liquidbounce/SimulatedPlayer";
    const PLAYER: &str = "net/minecraft/world/entity/player/Player";
    const NEW: &str = "(Lnet/minecraft/world/level/Level;Lcom/mojang/authlib/GameProfile;)V";
    const MODE: &str = "Lnet/minecraft/world/level/GameType;";
    const IS_MINOR: &str = "(Lnet/minecraft/world/phys/Vec3;)Z";
    const PUBLIC: AccessFlags = AccessFlags::PUBLIC;
    const PROTECTED: AccessFlags = AccessFlags::PROTECTED;

    let class = ClassBuilder::new(NAME)
        .super_class(PLAYER)
        .field(PUBLIC, "gameMode", MODE)
        .field(PUBLIC, "crouching", "Z")
        .field(PUBLIC, "sneaking", "Z")
        .method(PUBLIC, "<init>", NEW, |code| {
            code.aload(0)
                .aload(1)
                .aload(2)
                .invokespecial(PLAYER, "<init>", NEW)
                .return_();
        })
        .method(
            PUBLIC,
            "gameMode",
            "()Lnet/minecraft/world/level/GameType;",
            |code| {
                code.aload(0).getfield(NAME, "gameMode", MODE).areturn();
            },
        )
        .method(PUBLIC, "isCrouching", "()Z", |code| {
            code.aload(0).getfield(NAME, "crouching", "Z").ireturn();
        })
        .method(PUBLIC, "isShiftKeyDown", "()Z", |code| {
            code.aload(0).getfield(NAME, "sneaking", "Z").ireturn();
        })
        .method(PUBLIC, "isUnderWater", "()Z", |code| {
            code.aload(0)
                .getfield(PLAYER, "wasUnderwater", "Z")
                .ireturn();
        })
        .method(PUBLIC, "isSuppressingSlidingDownLadder", "()Z", |code| {
            let flies = code.new_label();
            code.aload(0)
                .invokevirtual(
                    PLAYER,
                    "getAbilities",
                    "()Lnet/minecraft/world/entity/player/Abilities;",
                )
                .getfield("net/minecraft/world/entity/player/Abilities", "flying", "Z")
                .ifne(flies);
            code.aload(0)
                .invokespecial(PLAYER, "isSuppressingSlidingDownLadder", "()Z")
                .ireturn();
            code.place(flies).iconst(0).ireturn();
        })
        // It moves itself, as if the server had no say.
        .method(PROTECTED, "isLocalClientAuthoritative", "()Z", |code| {
            code.iconst(1).ireturn();
        })
        .method(PUBLIC, "isClientAuthoritative", "()Z", |code| {
            code.iconst(0).ireturn();
        })
        .method(PUBLIC, "isEffectiveAi", "()Z", |code| {
            code.iconst(1).ireturn();
        })
        .method(PROTECTED, "pushEntities", "()V", |code| {
            code.return_();
        })
        // What these do comes from the mixin.
        .method(PUBLIC, "aiStep", "()V", |code| {
            code.aload(0)
                .invokespecial(PLAYER, "aiStep", "()V")
                .return_();
        })
        .method(PROTECTED, "applyInput", "()V", |code| {
            code.return_();
        })
        .method(PROTECTED, "isHorizontalCollisionMinor", IS_MINOR, |code| {
            code.iconst(0).ireturn();
        });
    let bytes = class
        .to_bytes(&Hierarchy::new())
        .map_err(|error| Error::msg(format!("cannot make the simulated player: {error}")))?;
    define_class(
        env,
        jni_str!(jni = patchit::jni, "liquidbounce/SimulatedPlayer"),
        &bytes,
    )
}
