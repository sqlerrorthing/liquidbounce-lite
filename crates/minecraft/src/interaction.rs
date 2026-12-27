//! Attacks and uses things for modules, the way the game does it when the user clicks.

use bindings::{IntoJava, JavaObject};
use client::action::{Block, Interact};
use client::event::{AttackEntityEvent, BlockingEvent};
use client::item::Hand;
use client::target::is_enemy;
use client::world::{self, is_miss};
use client::{Client, Rotation};
use patchit::jni::refs::Reference;
use patchit::{Env, Result};

use crate::actions::send;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::component::{DataComponentGetter, DataComponents};
use crate::net::minecraft::network::protocol::game::{
    ServerboundAttackPacket, ServerboundPunchPacket,
};
use crate::net::minecraft::sounds::SoundEvents;
use crate::net::minecraft::world::entity::ai::attributes::Attributes;
use crate::net::minecraft::world::entity::item::ItemEntity;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::projectile::arrow::AbstractArrow;
use crate::net::minecraft::world::entity::{Entity, ExperienceOrb, LivingEntity};
use crate::net::minecraft::world::item::component::PiercingWeapon;
use crate::net::minecraft::world::level::Level;
use crate::net::minecraft::world::phys::{BlockHitResult, EntityHitResult};
use crate::net::minecraft::world::{
    InteractionHand, InteractionResult, InteractionResult_Success, InteractionResult_SwingSource,
};
use crate::player::{pick_block, with_use_rotation};

/// For how many ticks the game does not attack after a click on nothing.
const MISS_TICKS: i32 = 10;

/// What became of a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// Nothing: the game goes on with the item, or the other hand.
    Passed,
    Failed,
    Worked {
        /// Whether the hand swings here, not when the server says so.
        swung: bool,
    },
}

impl Click {
    fn worked(self) -> bool {
        matches!(self, Self::Worked { .. })
    }
}

/// What the player looks at.
enum Target<'local> {
    Entity(Entity<'local>, EntityHitResult<'local>),
    Block(BlockHitResult<'local>),
}

/// Swings the hand after a click if the game would.
fn finish(
    env: &mut Env,
    player: &LocalPlayer,
    hand: &InteractionHand,
    result: InteractionResult,
) -> Result<Click> {
    let fail = InteractionResult::fail(env)?;
    if env.is_same_object(&result, &fail)? {
        return Ok(Click::Failed);
    }
    let Ok(success) = env.cast_local::<InteractionResult_Success>(result) else {
        return Ok(Click::Passed);
    };
    let swings = success.swing_source(env)?;
    let predicted = InteractionResult_SwingSource::predicted(env)?;
    let swung = env.is_same_object(&swings, &predicted)?;
    if swung {
        let living: &LivingEntity = player.as_ref();
        let animation = living
            .get_item_in_hand(env, hand)?
            .get_interact_animation(env)?;
        living.swing(env, hand, &animation, false)?;
    }
    Ok(Click::Worked { swung })
}

/// Uses the item in a hand, like a click into the air. `None` for the rotation is where the
/// player looks anyway. Tells whether that did something.
pub fn use_item(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    hand: Hand,
    rotation: Option<Rotation>,
) -> Result<bool> {
    let hand = hand.into_java(env)?;
    let game_mode = minecraft.game_mode(env)?;
    let result = with_use_rotation(rotation, || game_mode.use_item(env, player, &hand))?;
    let click = finish(env, player, &hand, result)?;
    if click.worked() {
        player.item_used(env, &hand)?;
    }
    Ok(click.worked())
}

/// Clicks on something with the item in a hand.
fn click(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    target: &Target,
    hand: Hand,
) -> Result<Click> {
    let hand = hand.into_java(env)?;
    let game_mode = minecraft.game_mode(env)?;
    match target {
        Target::Entity(entity, hit) => {
            let result = game_mode.interact(env, player, entity, hit, &hand)?;
            finish(env, player, &hand, result)
        }
        Target::Block(hit) => {
            let stack = AsRef::<LivingEntity>::as_ref(player).get_item_in_hand(env, &hand)?;
            let count = stack.get_count(env)?;
            let result = game_mode.use_item_on(env, player, &hand, hit)?;
            let click = finish(env, player, &hand, result)?;
            if click == (Click::Worked { swung: true })
                && !stack.is_empty(env)?
                && (stack.get_count(env)? != count
                    || AsRef::<Player>::as_ref(player).has_infinite_materials(env)?)
            {
                player.item_used(env, &hand)?;
            }
            Ok(click)
        }
    }
}

/// Starts to block with an item, and tells modules if that worked.
pub fn block(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    block: Block,
) -> Result<()> {
    let target = find_target(env, minecraft, player, &block)?;
    let clicked = match &target {
        Some(target) => block_at(env, minecraft, player, &block, target)?,
        None => false,
    };
    if clicked || block_in_air(env, minecraft, player, &block)? {
        let hand = block.hand;
        Client::get().bus().post(BlockingEvent { hand });
    }
    Ok(())
}

fn find_target<'local>(
    env: &mut Env<'local>,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    block: &Block,
) -> Result<Option<Target<'local>>> {
    match block.interact {
        Interact::Nothing => Ok(None),
        Interact::Entity { id, point } => {
            let level = minecraft.level(env)?;
            let entity = level.get_entity(env, id)?;
            if entity.is_null() {
                return Ok(None);
            }
            let border = level.get_world_border(env)?;
            let position = entity.block_position(env)?;
            if !border.is_within_bounds_block_pos(env, &position)? {
                return Ok(None);
            }
            let point = point.into_java(env)?;
            let hit = EntityHitResult::new_entity_vec3(env, &entity, &point)?;
            Ok(Some(Target::Entity(entity, hit)))
        }
        Interact::Block => {
            let reach: &Player = player.as_ref();
            let range = reach
                .block_interaction_range(env)?
                .max(reach.entity_interaction_range(env)?);
            let hit = pick_block(env, player.as_ref(), block.rotation, range, 1.0)?;
            if is_miss(env, &hit)? {
                return Ok(None);
            }
            Ok(Some(Target::Block(env.cast_local::<BlockHitResult>(hit)?)))
        }
    }
}

/// Clicks on something that is in the way, as a player with a shield does. Whether the
/// player blocks then.
fn block_at(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    block: &Block,
    target: &Target,
) -> Result<bool> {
    if !block.both_hands {
        return Ok(click(env, minecraft, player, target, block.hand)?.worked());
    }
    for hand in [Hand::Main, Hand::Off] {
        let click = click(env, minecraft, player, target, hand)?;
        let is_over = match target {
            Target::Entity(..) => click.worked(),
            Target::Block(_) => click != Click::Passed,
        };
        if is_over {
            // It opened a door, for example.
            return Ok(false);
        }
        if use_item(env, minecraft, player, hand, Some(block.rotation))? {
            return Ok(hand == block.hand);
        }
    }
    Ok(false)
}

fn block_in_air(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    block: &Block,
) -> Result<bool> {
    let hands: &[Hand] = if block.both_hands {
        &[Hand::Main, Hand::Off]
    } else {
        &[block.hand]
    };
    for &hand in hands {
        if use_item(env, minecraft, player, hand, Some(block.rotation))? {
            return Ok(hand == block.hand);
        }
    }
    Ok(false)
}

/// Lets modules know what the player is about to attack. `false` if one of them is against
/// it.
pub fn may_attack(env: &mut Env, entity: &Entity) -> Result<bool> {
    let event = Client::get().bus().post(AttackEntityEvent {
        entity: entity.get_id(env)?,
        cancelled: false,
    });
    if event.cancelled {
        return Ok(false);
    }
    let entity = world::Entity::new(env, entity)?;
    if is_enemy(&entity) {
        Client::get().combat().attacked();
        if let Some(player) = world::LocalPlayer::get() {
            player.set_target(&entity);
        }
    }
    Ok(true)
}

/// Attacks an entity wherever it is, and swings. See `Minecraft.startAttack`.
pub fn attack(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    id: i32,
    keep_sprint: bool,
) -> Result<()> {
    let entity = minecraft.level(env)?.get_entity(env, id)?;
    if entity.is_null() {
        return Ok(());
    }
    let game_mode = minecraft.game_mode(env)?;
    let is_spectator = game_mode.is_spectator(env)?;
    let living: &LivingEntity = player.as_ref();
    let stack = living.get_main_hand_item(env)?;
    let piercing = DataComponents::piercing_weapon(env)?;
    let piercing = AsRef::<DataComponentGetter>::as_ref(&stack).get2(env, &piercing)?;
    if !piercing.is_null() && !is_spectator {
        // It hits everything in front of the player.
        let animation = stack.get_attack_animation(env)?;
        let weapon = env.cast_local::<PiercingWeapon>(piercing)?;
        game_mode.piercing_attack(env, &animation, &weapon)?;
        return Ok(());
    }
    if !is_attackable(env, &entity, player)? || !may_attack(env, &entity)? {
        return Ok(());
    }
    // The cooldown starts again with the packet.
    let critical = keep_sprint && is_critical();
    game_mode.ensure_has_sent_carried_item(env)?;
    let packet = ServerboundAttackPacket::new(env, id)?;
    send(env, player, packet)?;
    if keep_sprint {
        show_hit(env, player, &entity, critical)?;
    } else if !is_spectator {
        AsRef::<Player>::as_ref(player).attack(env, &entity)?;
    }
    living.set_attack_strength_ticker(env, 0)?;
    swing(env, player)
}

/// The server kicks players that attack anything else.
fn is_attackable(env: &mut Env, entity: &Entity, player: &LocalPlayer) -> Result<bool> {
    Ok(!is::<ItemEntity>(env, entity)
        && !is::<ExperienceOrb>(env, entity)
        && !env.is_same_object(entity, player)?
        && (!is::<AbstractArrow>(env, entity) || entity.is_attackable(env)?))
}

/// Whether an entity is a `T`.
fn is<T: Reference>(env: &mut Env, entity: &Entity) -> bool {
    env.as_cast::<T>(entity).is_ok()
}

/// Whether a hit now is a critical one, if the player does not sprint.
fn is_critical() -> bool {
    let client = Client::get();
    world::LocalPlayer::get().is_some_and(|player| {
        client
            .combat()
            .is_critical(&client.timer(), &client.server(), &player)
    })
}

/// What of `Player.attack` does not slow the player down: the sparks of a hit.
fn show_hit(env: &mut Env, player: &LocalPlayer, entity: &Entity, is_critical: bool) -> Result<()> {
    let living: &LivingEntity = player.as_ref();
    let fighter: &Player = player.as_ref();
    let own: &Entity = player.as_ref();
    let damage = if living.is_auto_spin_attack(env)? {
        living.auto_spin_attack_dmg(env)?
    } else {
        let damage = Attributes::attack_damage(env)?;
        living.get_attribute_value(env, &damage)? as f32
    };
    let source = own.damage_sources(env)?.player_attack(env, fighter)?;
    let enchanted = fighter.get_enchanted_damage(env, entity, damage, &source)? - damage;
    let charge = fighter.get_attack_strength_scale(env, 0.5)?;
    if damage * (0.2 + charge * charge * 0.8) <= 0.0 && enchanted * charge <= 0.0 {
        return Ok(());
    }
    if enchanted * charge > 0.0 {
        player.magic_crit(env, entity)?;
    }
    if is_critical {
        let (x, y, z) = (own.get_x(env)?, own.get_y(env)?, own.get_z(env)?);
        let sound = SoundEvents::player_attack_crit(env)?;
        let category = own.get_sound_source(env)?;
        let level: Level = own.level(env)?;
        level.play_sound_entity_double_double_double_sound_event_sound_source_float_float(
            env,
            Entity::null(),
            x,
            y,
            z,
            &sound,
            &category,
            1.0,
            1.0,
        )?;
        player.crit(env, entity)?;
    }
    Ok(())
}

/// Swings at whatever the crosshair is on, and hits it only if it is a block.
pub fn miss(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<()> {
    let hit = minecraft.hit_result(env)?;
    let game_mode = minecraft.game_mode(env)?;
    if !hit.is_null() {
        let is_miss = is_miss(env, &hit)?;
        match env.cast_local::<BlockHitResult>(hit) {
            Ok(hit) if !is_miss => {
                let (position, side) = (hit.get_block_pos(env)?, hit.get_direction(env)?);
                game_mode.start_destroy_block(env, &position, &side)?;
            }
            _ if game_mode.has_miss_time(env)? => minecraft.set_miss_time(env, MISS_TICKS)?,
            _ => {}
        }
    }
    swing(env, player)
}

/// Swings the main hand, as every attack does.
fn swing(env: &mut Env, player: &LocalPlayer) -> Result<()> {
    let living: &LivingEntity = player.as_ref();
    let hand = InteractionHand::main_hand(env)?;
    let animation = living.get_main_hand_item(env)?.get_attack_animation(env)?;
    living.swing(env, &hand, &animation, false)?;
    let packet = ServerboundPunchPacket::instance(env)?;
    send(env, player, packet)
}
