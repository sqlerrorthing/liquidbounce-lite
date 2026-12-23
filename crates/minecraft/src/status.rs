//! What the events at the start of a tick tell about the local player.

use std::cell::Cell;

use client::Client;
use client::event::{EquipmentEvent, PlayerUpdateEvent};
use client::item::{Equipment, Hand, ItemKind, Stack};
use client::modules::player::FastExp;
use client::{DVec3, MovementKeys, PlayerStatus, UsedItem};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::Holder;
use crate::net::minecraft::core::component::{DataComponentHolder, DataComponents};
use crate::net::minecraft::resources::ResourceKey;
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::effect::MobEffects;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, EquipmentSlot, ExperienceOrb, LivingEntity};
use crate::net::minecraft::world::item::enchantment::Enchantments;
use crate::net::minecraft::world::item::{ItemStack, Items};
use crate::player::{is_container_open, is_inventory_or_chest_open, player_view};

patchit::java_class! {
    JavaIterable => java.lang.Iterable,
    methods { fn iterator() -> JIterator },
}

pub fn update_player(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    keys: MovementKeys,
) -> Result<()> {
    let event = PlayerUpdateEvent {
        player: status(env, player)?,
        keys,
        use_key: minecraft.options(env)?.key_use(env)?.is_down(env)?,
        inventory_or_chest_open: is_inventory_or_chest_open(env, minecraft)?,
    };
    Client::get().bus().post(event);
    Ok(())
}

fn status(env: &mut Env, player: &LocalPlayer) -> Result<PlayerStatus> {
    let entity: &Entity = player.as_ref();
    let velocity = entity.get_delta_movement(env)?;
    let movement = player.input(env)?.move_vector(env)?;
    let regeneration = MobEffects::regeneration(env)?;
    Ok(PlayerStatus {
        velocity: DVec3::new(velocity.x(env)?, velocity.y(env)?, velocity.z(env)?),
        moving: movement.x(env)? != 0.0 || movement.y(env)? != 0.0,
        on_ground: entity.on_ground(env)?,
        in_liquid: entity.is_in_liquid(env)?,
        regenerating: AsRef::<LivingEntity>::as_ref(player).has_effect(env, &regeneration)?,
        age: unsigned(entity.tick_count(env)?),
        used_item: used_item(env, player.as_ref())?,
    })
}

fn used_item(env: &mut Env, player: &LivingEntity) -> Result<Option<UsedItem>> {
    if !player.is_using_item(env)? {
        return Ok(None);
    }
    let stack = player.get_use_item(env)?;
    let kind = item_kind(env, &stack)?;
    let hand = player.get_used_item_hand(env)?;
    let main_hand = InteractionHand::main_hand(env)?;
    let consumable = DataComponents::consumable(env)?;
    let components = env.cast_local::<DataComponentHolder>(stack)?;
    Ok(Some(UsedItem {
        kind,
        hand: if env.is_same_object(&hand, &main_hand)? {
            Hand::Main
        } else {
            Hand::Off
        },
        consumable: components.has(env, &consumable)?,
        ticks: unsigned(player.get_ticks_using_item(env)?),
    }))
}

/// Emits an [`EquipmentEvent`], if someone needs it.
pub fn update_equipment(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<()> {
    if !Client::get().modules().is_running_and(|_: &FastExp| true) {
        return Ok(());
    }
    let event = EquipmentEvent {
        view: player_view(env, player)?,
        equipment: env.with_local_frame(128, |env| equipment(env, player))?,
        dead: AsRef::<LivingEntity>::as_ref(player).is_dead_or_dying(env)?,
        container_open: is_container_open(env, minecraft)?,
        experience_coming: is_experience_coming(env, minecraft, player)?,
    };
    Client::get().bus().post(event);
    Ok(())
}

fn equipment(env: &mut Env, player: &LocalPlayer) -> Result<Equipment> {
    let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
    let mut hotbar = [Stack::default(); 9];
    for (slot, stack) in (0..).zip(&mut hotbar) {
        let item = inventory.get_item(env, slot)?;
        *stack = read_stack(env, &item)?;
    }
    let slots = [
        EquipmentSlot::mainhand(env)?,
        EquipmentSlot::offhand(env)?,
        EquipmentSlot::head(env)?,
        EquipmentSlot::chest(env)?,
        EquipmentSlot::legs(env)?,
        EquipmentSlot::feet(env)?,
    ];
    let mut worn = [Stack::default(); 6];
    for (slot, stack) in slots.iter().zip(&mut worn) {
        let item = AsRef::<LivingEntity>::as_ref(player).get_item_by_slot(env, slot)?;
        *stack = read_stack(env, &item)?;
    }
    let [main_hand, off_hand, armor @ ..] = worn;
    Ok(Equipment {
        hotbar,
        main_hand,
        off_hand,
        armor,
    })
}

fn read_stack(env: &mut Env, stack: &ItemStack) -> Result<Stack> {
    if stack.is_empty(env)? {
        return Ok(Stack::default());
    }
    Ok(Stack {
        kind: item_kind(env, stack)?,
        count: unsigned(stack.get_count(env)?),
        damage: unsigned(stack.get_damage_value(env)?),
        max_damage: unsigned(stack.get_max_damage(env)?),
        mending: has_mending(env, stack)?,
    })
}

fn item_kind(env: &mut Env, stack: &ItemStack) -> Result<ItemKind> {
    let item = stack.get_item(env)?;
    let bottle = Items::experience_bottle(env)?;
    let crossbow = Items::crossbow(env)?;
    Ok(if env.is_same_object(&item, &bottle)? {
        ItemKind::ExperienceBottle
    } else if env.is_same_object(&item, &crossbow)? {
        ItemKind::Crossbow
    } else {
        ItemKind::Other
    })
}

fn has_mending(env: &mut Env, stack: &ItemStack) -> Result<bool> {
    let mending = Enchantments::mending(env)?;
    Ok(enchantment_level(env, stack, &mending)? > 0)
}

/// The level of an enchantment, 0 without it.
pub fn enchantment_level(env: &mut Env, stack: &ItemStack, kind: &ResourceKey) -> Result<u32> {
    let enchantments = stack.get_enchantments(env)?;
    let level = Cell::new(0);
    let kinds = enchantments.key_set(env)?;
    any(env, kinds, |env, enchantment| {
        let enchantment = env.cast_local::<Holder>(enchantment)?;
        let found = enchantment.is_resource_key(env, kind)?;
        if found {
            level.set(unsigned(enchantments.get_level(env, &enchantment)?));
        }
        Ok(found)
    })?;
    Ok(level.get())
}

/// Whether an orb flies to the player, faster than the player moves.
fn is_experience_coming(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
) -> Result<bool> {
    let speed = speed_squared(env, player.as_ref())?;
    let entities = minecraft.level(env)?.entities_for_rendering(env)?;
    any(env, entities, |env, entity| {
        let Ok(orb) = env.cast_local::<ExperienceOrb>(entity) else {
            return Ok(false);
        };
        let follows = orb.following_player(env)?;
        Ok(env.is_same_object(&follows, player)? && speed_squared(env, orb.as_ref())? > speed)
    })
}

fn speed_squared(env: &mut Env, entity: &Entity) -> Result<f64> {
    let velocity = entity.get_delta_movement(env)?;
    Ok(DVec3::new(velocity.x(env)?, velocity.y(env)?, velocity.z(env)?).length_squared())
}

/// Whether `f` is true for one of the elements of an `Iterable`.
fn any<'local>(
    env: &mut Env<'local>,
    iterable: impl Into<JObject<'local>>,
    f: impl for<'frame> Fn(&mut Env<'frame>, JObject<'frame>) -> Result<bool>,
) -> Result<bool> {
    let iterable = iterable.into();
    let iterator = env.cast_local::<JavaIterable>(iterable)?.iterator(env)?;
    while iterator.has_next(env)? {
        let found = env.with_local_frame(16, |env| match iterator.next(env)? {
            Some(element) => f(env, element),
            None => Ok(false),
        })?;
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A count of the game, which has no unsigned numbers.
pub fn unsigned(count: i32) -> u32 {
    count.try_into().unwrap_or(0)
}
