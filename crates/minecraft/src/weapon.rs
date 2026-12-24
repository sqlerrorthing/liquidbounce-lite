//! What the items in the hotbar are worth as weapons.

use std::cell::Cell;

use client::weapon::{WeaponEnchantments, WeaponItem, Weapons};
use client::world::WeaponKind;
use patchit::{Env, Result};

use crate::java::java;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::component::{
    DataComponentGetter, DataComponentHolder, DataComponents,
};
use crate::net::minecraft::core::{Holder, TypedInstance};
use crate::net::minecraft::tags::ItemTags;
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::entity::ai::attributes::{Attribute, Attributes};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{EquipmentSlot, LivingEntity};
use crate::net::minecraft::world::item::component::ItemAttributeModifiers;
use crate::net::minecraft::world::item::enchantment::Enchantable;
use crate::net::minecraft::world::item::{ItemStack, MaceItem};
use crate::status::{any, unsigned};

pub fn read_weapons(env: &mut Env, player: &LocalPlayer) -> Result<Weapons> {
    let living: &LivingEntity = player.as_ref();
    let damage = BaseAttribute::read(env, living, Attributes::attack_damage)?;
    let speed = BaseAttribute::read(env, living, Attributes::attack_speed)?;
    let inventory = java!(env, player.to::<Player>().get_inventory());
    let mut hotbar = [None; 9];
    for (slot, item) in (0..).zip(&mut hotbar) {
        *item = env.with_local_frame(64, |env| {
            let stack = inventory.get_item(env, slot)?;
            read_item(env, &stack, &damage, &speed)
        })?;
    }
    Ok(Weapons {
        hotbar,
        hand: WeaponItem {
            base_damage: damage.sanitize(env, damage.base)?,
            attack_speed: speed.sanitize(env, speed.base)?,
            ..WeaponItem::default()
        },
        can_smash: MaceItem::can_smash_attack(env, living)?,
        consumes_main_hand: consumes_main_hand(env, living)?,
    })
}

/// An attribute of the player, without the item in the hand and without effects.
struct BaseAttribute<'local> {
    holder: Holder<'local>,
    attribute: Attribute<'local>,
    base: f64,
}

impl<'local> BaseAttribute<'local> {
    fn read<E>(
        env: &mut Env<'local>,
        player: &LivingEntity,
        get: impl FnOnce(&mut Env<'local>) -> std::result::Result<Holder<'local>, E>,
    ) -> Result<Self>
    where
        patchit::Error: From<E>,
    {
        let holder = get(env)?;
        let attribute = holder.value(env)?;
        Ok(Self {
            attribute: env.cast_local::<Attribute>(attribute)?,
            base: player.get_attribute_base_value(env, &holder)?,
            holder,
        })
    }

    fn sanitize(&self, env: &mut Env, value: f64) -> Result<f64> {
        Ok(self.attribute.sanitize_value(env, value)?)
    }

    /// What it is with an item in the main hand.
    fn with(&self, env: &mut Env, modifiers: &ItemAttributeModifiers) -> Result<f64> {
        let slot = EquipmentSlot::mainhand(env)?;
        let value = modifiers.compute(env, &self.holder, self.base, &slot)?;
        self.sanitize(env, value)
    }
}

fn read_item(
    env: &mut Env,
    stack: &ItemStack,
    damage: &BaseAttribute,
    speed: &BaseAttribute,
) -> Result<Option<WeaponItem>> {
    if stack.is_empty(env)? {
        return Ok(None);
    }
    let components: &DataComponentGetter = stack.as_ref();
    let modifiers = DataComponents::attribute_modifiers(env)?;
    let modifiers = components.get2(env, &modifiers)?;
    let (base_damage, attack_speed) = if modifiers.is_null() {
        (
            damage.sanitize(env, damage.base)?,
            speed.sanitize(env, speed.base)?,
        )
    } else {
        let modifiers = env.cast_local::<ItemAttributeModifiers>(modifiers)?;
        (damage.with(env, &modifiers)?, speed.with(env, &modifiers)?)
    };
    let enchantable = DataComponents::enchantable(env)?;
    let enchantable = components.get2(env, &enchantable)?;
    let enchantability = if enchantable.is_null() {
        0
    } else {
        env.cast_local::<Enchantable>(enchantable)?.value(env)?
    };
    let (max_damage, taken) = (stack.get_max_damage(env)?, stack.get_damage_value(env)?);
    Ok(Some(WeaponItem {
        kind: weapon_kind(env, stack)?,
        base_damage,
        attack_speed,
        enchantments: read_enchantments(env, stack)?,
        durability: unsigned(max_damage - taken),
        enchantability: unsigned(enchantability),
    }))
}

fn read_enchantments(env: &mut Env, stack: &ItemStack) -> Result<WeaponEnchantments> {
    let enchantments = stack.get_enchantments(env)?;
    let levels = Cell::new(WeaponEnchantments::default());
    let kinds = enchantments.key_set(env)?;
    any(env, kinds, |env, enchantment| {
        let enchantment = env.cast_local::<Holder>(enchantment)?;
        let level = unsigned(enchantments.get_level(env, &enchantment)?);
        let name = enchantment.get_registered_name(env)?.to_string();
        let mut read = levels.get();
        let known = match name.strip_prefix("minecraft:").unwrap_or_default() {
            "sharpness" => &mut read.sharpness,
            "smite" => &mut read.smite,
            "bane_of_arthropods" => &mut read.bane_of_arthropods,
            "knockback" => &mut read.knockback,
            "fire_aspect" => &mut read.fire_aspect,
            "sweeping_edge" => &mut read.sweeping_edge,
            "looting" => &mut read.looting,
            "unbreaking" => &mut read.unbreaking,
            "mending" => &mut read.mending,
            "vanishing_curse" => &mut read.vanishing_curse,
            _ => return Ok(false),
        };
        *known = level;
        levels.set(read);
        Ok(false)
    })?;
    Ok(levels.get())
}

/// Whether the player eats or drinks what is in the main hand.
fn consumes_main_hand(env: &mut Env, player: &LivingEntity) -> Result<bool> {
    if !player.is_using_item(env)? {
        return Ok(false);
    }
    let (hand, main_hand) = (
        player.get_used_item_hand(env)?,
        InteractionHand::main_hand(env)?,
    );
    let stack = player.get_use_item(env)?;
    let consumable = DataComponents::consumable(env)?;
    let components: &DataComponentHolder = stack.as_ref();
    Ok(env.is_same_object(&hand, &main_hand)? && components.has(env, &consumable)?)
}

pub fn weapon_kind(env: &mut Env, stack: &ItemStack) -> Result<WeaponKind> {
    let tags = [
        (ItemTags::swords(env)?, WeaponKind::Sword),
        (ItemTags::axes(env)?, WeaponKind::Axe),
        (ItemTags::spears(env)?, WeaponKind::Spear),
        (ItemTags::pickaxes(env)?, WeaponKind::Pickaxe),
        (ItemTags::shovels(env)?, WeaponKind::Shovel),
        (ItemTags::hoes(env)?, WeaponKind::Hoe),
    ];
    let item: &TypedInstance = stack.as_ref();
    for (tag, kind) in &tags {
        if item.is_tag_key(env, tag)? {
            return Ok(*kind);
        }
    }
    let mace = java!(env, stack.get_item().try_to::<MaceItem>());
    Ok(if mace.is_some() {
        WeaponKind::Mace
    } else {
        WeaponKind::Other
    })
}
