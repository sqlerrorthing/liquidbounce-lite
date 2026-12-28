//! [`LocalPlayer`].

use std::cell::Cell;

use bindings::java::java;
use bindings::net::minecraft::client::Minecraft;
use bindings::net::minecraft::client::gui::screens::inventory::{ContainerScreen, InventoryScreen};
use bindings::net::minecraft::client::multiplayer::PlayerInfo;
use bindings::net::minecraft::client::player as game;
use bindings::net::minecraft::core::BlockPos;
use bindings::net::minecraft::world::effect::MobEffects;
use bindings::net::minecraft::world::entity::EntitySelector;
use bindings::net::minecraft::world::entity::ai::attributes::Attributes;
use bindings::net::minecraft::world::item::MaceItem;
use bindings::net::minecraft::world::level::CollisionGetter;
use bindings::net::minecraft::world::level::block::WebBlock;
use bindings::net::minecraft::world::level::block::state::BlockBehaviour_BlockStateBase;
use bindings::net::minecraft::world::phys::{BlockHitResult, HitResult};
use bindings::net::minecraft::world::entity::LivingEntity;
use bindings::{Env, Error, FromJava, IntoJava, JavaObject, Result, java_object};

use super::sidebar::sidebar;
use super::{Entity, HeldItem, Level, Shapes, Sidebar, clip, is_miss, simulation};
use crate::input::is_held;
use crate::item::Hand;
use crate::{Aabb, DVec3, PlayerView, Rotation};

/// A weapon that attacks this often has no cooldown.
pub const NO_COOLDOWN_SPEED: f64 = 20.0;

/// For how many ticks an enemy that was attacked is the [target](LocalPlayer::target).
const TARGET_TICKS: u32 = 20;

thread_local! {
    /// The id of who was attacked last, and the age of the player then.
    static TARGET: Cell<Option<(i32, u32)>> = const { Cell::new(None) };
}

/// How close to the eyes of the player an attack has to hit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackRange {
    pub min: f64,
    pub max: f64,
    /// By how much a hit may be outside of the range.
    pub margin: f64,
}

/// What the crosshair of the game is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Crosshair {
    /// The game has not looked yet, or a block without anything to click on.
    #[default]
    Unknown,
    Entity,
    Block,
    /// Nothing within reach.
    Miss,
}

/// The player of the user. Has all methods of [`Entity`] too.
#[java_object(game::LocalPlayer, extends = Entity)]
pub struct LocalPlayer;

#[java_object]
impl LocalPlayer {
    /// `None` outside of a world.
    pub fn get() -> Option<Self> {
        Minecraft::get_instance().player()
    }

    /// The camera's rotation, whatever modules made of it for the server.
    pub fn view(&self, env: &mut Env) -> Result<PlayerView> {
        player_view(env, self.java())
    }

    /// Whether the user sees with the eyes of the player, and not the player.
    pub fn is_in_first_person(&self) -> bool {
        Minecraft::get_instance()
            .options()
            .get_camera_type()
            .is_first_person()
    }

    pub fn is_swimming(&self) -> bool {
        self.is_swimming()
    }

    pub fn is_under_water(&self) -> bool {
        self.is_under_water()
    }

    pub fn jump_from_ground(&self) {
        self.to::<LivingEntity>().jump_from_ground()
    }

    pub fn is_dead(&self) -> bool {
        self.is_dead_or_dying()
    }

    pub fn is_gliding(&self) -> bool {
        self.is_fall_flying()
    }

    /// Whether it jumps as soon as it is on the ground.
    pub fn is_jumping(&self) -> bool {
        self.jumping()
    }

    /// Whether it uses an item: eats, blocks, ...
    pub fn is_using_item(&self) -> bool {
        self.is_using_item()
    }

    pub fn is_blocking(&self) -> bool {
        self.is_blocking()
    }

    /// Whether it breaks a block.
    pub fn is_breaking(&self) -> bool {
        Minecraft::get_instance().game_mode().is_destroying()
    }

    /// The slot that the user selected.
    pub fn selected_slot(&self) -> usize {
        self.get_inventory().get_selected_slot()
    }

    /// The item in the main hand.
    pub fn held_item(&self) -> Option<HeldItem> {
        self.get_main_hand_item()
    }

    /// The item in the other hand, if there is one.
    pub fn off_hand_item(&self, env: &mut Env) -> Result<Option<HeldItem>> {
        let stack = self.java().get_offhand_item(env)?;
        if stack.is_empty(env)? {
            return Ok(None);
        }
        HeldItem::new(env, &stack).map(Some)
    }

    /// All items it has, the armor and the other hand too.
    pub fn items(&self, env: &mut Env) -> Result<Vec<HeldItem>> {
        let inventory = self.java().get_inventory(env)?;
        let mut items = Vec::new();
        for slot in 0..inventory.get_container_size(env)? {
            items.extend(env.with_local_frame(4, |env| {
                let stack = inventory.get_item(env, slot)?;
                Ok::<_, Error>(match stack.is_empty(env)? {
                    true => None,
                    false => Some(HeldItem::new(env, &stack)?),
                })
            })?);
        }
        Ok(items)
    }

    /// 20 if it is not hungry.
    pub fn food(&self) -> u32 {
        self.get_food_data().get_food_level()
    }

    pub fn experience_level(&self) -> u32 {
        self.experience_level()
    }

    /// Towards the next level, from 0 to 1.
    pub fn experience_progress(&self) -> f32 {
        self.experience_progress()
    }

    /// `survival`, `creative`, ...
    pub fn game_mode(&self) -> String {
        Minecraft::get_instance()
            .game_mode()
            .get_player_mode()
            .get_name()
    }

    /// In milliseconds. 0 for a moment after joining.
    pub fn ping(&self) -> u32 {
        Minecraft::get_instance()
            .get_connection()
            .get_player_info_string(&self.get_scoreboard_name())
            .try_to::<PlayerInfo>()
            .get_latency()
    }

    /// The scoreboard that it sees at the side of the screen.
    pub fn sidebar(&self, env: &mut Env) -> Result<Option<Sidebar>> {
        sidebar(env, self.java())
    }

    /// Whether the survival inventory is on the screen.
    pub fn is_inventory_open(&self) -> bool {
        Minecraft::get_instance()
            .gui()
            .screen()
            .try_to::<InventoryScreen>()
    }

    /// Whether a chest is on the screen.
    pub fn is_chest_open(&self) -> bool {
        Minecraft::get_instance()
            .gui()
            .screen()
            .try_to::<ContainerScreen>()
    }

    /// Whether the user holds the key or button down that attacks.
    pub fn holds_attack_key(&self, env: &mut Env) -> Result<bool> {
        let key = java!(env, Minecraft::get_instance().options().key_attack());
        is_held(env, &key)
    }

    /// The same for the one that uses items.
    pub fn holds_use_key(&self, env: &mut Env) -> Result<bool> {
        let key = java!(env, Minecraft::get_instance().options().key_use());
        is_held(env, &key)
    }

    /// How far it reaches entities.
    pub fn entity_range(&self) -> f64 {
        self.get_attribute_value(&Attributes::entity_interaction_range())
    }

    /// Attacks per second with full damage.
    fn attack_speed(&self) -> f64 {
        self.get_attribute_value(&Attributes::attack_speed())
    }

    /// The ticks from one attack to the next with full damage.
    pub fn attack_delay(&self) -> f32 {
        self.get_current_item_attack_strength_delay()
    }

    /// For how many ticks it cannot attack after hitting nothing.
    pub fn miss_time(&self) -> u32 {
        Minecraft::get_instance().miss_time()
    }

    /// Whether a hit with a mace now is a smash attack.
    pub fn can_smash(&self) -> bool {
        MaceItem::can_smash_attack(self)
    }

    /// Whether the game lets it attack with the item in its hand now.
    pub fn can_use_weapon(&self, env: &mut Env) -> Result<bool> {
        let player = self.java();
        let stack = player.get_main_hand_item(env)?;
        let features = java!(env, Minecraft::get_instance().level().enabled_features());
        Ok(stack.is_item_enabled(env, &features)?
            && !player.cannot_attack_with_item(env, &stack, 0)?)
    }

    /// How far it hits with the item in its hand.
    pub fn attack_range(&self, env: &mut Env) -> Result<AttackRange> {
        let player = self.java();
        let stack = player.get_main_hand_item(env)?;
        let range = player.get_attack_range_with(env, &stack)?;
        Ok(AttackRange {
            min: range.effective_min_range(env, player)?.into(),
            max: range.effective_max_range(env, player)?.into(),
            margin: range.hitbox_margin(env)?.into(),
        })
    }

    /// The first hand with an item that blocks hits and can be used now.
    pub fn blocking_hand(&self, env: &mut Env) -> Result<Option<Hand>> {
        let player = self.java();
        let cooldowns = player.get_cooldowns(env)?;
        let features = java!(env, Minecraft::get_instance().level().enabled_features());
        for hand in [Hand::Main, Hand::Off] {
            let stack = java!(env, player.get_item_in_hand(&{ hand.into_java(env)? }));
            if HeldItem::new(env, &stack)?.blocks_hits()
                && stack.is_item_enabled(env, &features)?
                && !cooldowns.is_on_cooldown(env, &stack)?
            {
                return Ok(Some(hand));
            }
        }
        Ok(None)
    }

    /// Whether nothing but the ground and the sprint stands against critical hits.
    pub fn can_crit(&self, env: &mut Env) -> Result<bool> {
        let player = self.java();
        if player.is_in_liquid(env)?
            || player.is_passenger(env)?
            || player.on_climbable(env)?
            || player.is_no_gravity(env)?
            || player.is_hands_busy(env)?
            || player.get_abilities(env)?.flying(env)?
        {
            return Ok(false);
        }
        let effects = [
            MobEffects::levitation(env)?,
            MobEffects::blindness(env)?,
            MobEffects::slow_falling(env)?,
        ];
        for effect in &effects {
            if player.has_effect(env, effect)? {
                return Ok(false);
            }
        }
        Ok(!is_in_cobweb(env, player)?)
    }

    pub fn crosshair(&self, env: &mut Env) -> Result<Crosshair> {
        let hit = java!(env, Minecraft::get_instance().hit_result());
        if hit.is_null() {
            return Ok(Crosshair::Unknown);
        }
        if is_miss(env, &hit)? {
            return Ok(Crosshair::Miss);
        }
        let Ok(hit) = env.cast_local::<BlockHitResult>(hit) else {
            return Ok(Crosshair::Entity);
        };
        let state = java!(
            env,
            { self.java() }
                .level()
                .get_block_state(&hit.get_block_pos())
        );
        let state: &BlockBehaviour_BlockStateBase = state.as_ref();
        Ok(if state.is_air(env)? {
            Crosshair::Unknown
        } else {
            Crosshair::Block
        })
    }

    /// Where a ray ends: at the first block, or at `to` if there is none.
    pub fn end_of_ray(
        &self,
        env: &mut Env,
        from: DVec3,
        to: DVec3,
        shapes: Shapes,
    ) -> Result<Option<DVec3>> {
        let (from, to) = (from.into_java(env)?, to.into_java(env)?);
        let hit = clip(env, self.java(), &from, &to, shapes)?;
        let end = AsRef::<HitResult>::as_ref(&hit).get_location(env)?;
        DVec3::from_java(env, &end).map(Some)
    }

    /// Whether no block is between two points.
    pub fn is_free(&self, env: &mut Env, from: DVec3, to: DVec3, shapes: Shapes) -> Result<bool> {
        let (from, to) = (from.into_java(env)?, to.into_java(env)?);
        let hit = clip(env, self.java(), &from, &to, shapes)?;
        is_miss(env, &hit)
    }

    /// Whether a block takes up space in the box.
    pub fn collides_in(&self, env: &mut Env, hitbox: Aabb) -> Result<bool> {
        let (player, hitbox) = (self.java(), hitbox.into_java(env)?);
        let level = player.level(env)?;
        let level: &CollisionGetter = level.as_ref();
        Ok(!level.no_block_collision_entity_aabb(env, player, &hitbox)?)
    }

    /// The other entities whose hitboxes are at most `distance` away from the eyes.
    pub fn entities_within(&self, env: &mut Env, distance: f64) -> Result<Vec<Entity>> {
        let (player, eyes) = (self.java(), self.eyes());
        let area = Aabb::new(eyes - distance, eyes + distance).into_java(env)?;
        let filter = EntitySelector::no_spectators(env)?;
        let level = player.level(env)?;
        let found = level.get_entities_entity_aabb_predicate(env, player, &area, &filter)?;
        let mut entities = Vec::<Entity>::from_java(env, found)?;
        entities.retain(|it| it.hitbox().distance_squared(eyes) <= distance * distance);
        Ok(entities)
    }

    /// After how many ticks it lands without jumping again, if `motion` pushes it first.
    /// `None` if that takes more than `ticks`.
    pub fn landing(&self, env: &mut Env, motion: DVec3, ticks: u32) -> Result<Option<u32>> {
        simulation::landing(env, self.java(), motion, ticks)
    }
}

impl LocalPlayer {
    /// The enemy that it attacked within the last second.
    pub fn target(&self) -> Option<Entity> {
        let (id, attacked) = TARGET.get()?;
        // In another world the player is a new one.
        let ticks = self.age().checked_sub(attacked)?;
        if ticks >= TARGET_TICKS {
            return None;
        }
        let target = Level::get()?.entity(id)?;
        (target.is_living() && target.is_alive()).then_some(target)
    }

    /// It attacks an enemy.
    pub fn set_target(&self, target: &Entity) {
        TARGET.set(Some((target.id(), self.age())));
    }

    /// Whether attacks have a cooldown at all.
    pub fn has_cooldown(&self) -> bool {
        self.attack_speed() < NO_COOLDOWN_SPEED
    }
}

/// Where a player looks from, and to.
pub fn player_view(env: &mut Env, player: &game::LocalPlayer) -> Result<PlayerView> {
    let eyes = player.get_eye_position(env)?;
    Ok(PlayerView {
        eyes: DVec3::from_java(env, eyes)?,
        rotation: Rotation::new(player.get_y_rot(env)?, player.get_x_rot(env)?),
    })
}

fn is_in_cobweb(env: &mut Env, player: &game::LocalPlayer) -> Result<bool> {
    let hitbox = player.get_bounding_box(env)?;
    let hitbox = Aabb::from_java(env, hitbox)?;
    let level = player.level(env)?;
    let (min, max) = (hitbox.min.floor().as_ivec3(), hitbox.max.floor().as_ivec3());
    for x in min.x..=max.x {
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                let is_web = env.with_local_frame(8, |env| {
                    let position = BlockPos::new(env, x, y, z)?;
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
