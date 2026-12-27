//! [`HeldItem`].

use std::cell::Cell;

use bindings::java::{any, java};
use bindings::net::minecraft::core::component::{DataComponentHolder, DataComponents};
use bindings::net::minecraft::core::registries::BuiltInRegistries;
use bindings::net::minecraft::core::{Holder, TypedInstance};
use bindings::net::minecraft::resources::ResourceKey;
use bindings::net::minecraft::tags::ItemTags;
use bindings::net::minecraft::world::item::enchantment::Enchantments;
use bindings::net::minecraft::world::item::{ItemStack, ItemUseAnimation, MaceItem};
use bindings::{Env, FromJava, JavaObject, Result, java_object};

/// The kinds of weapons, and of tools that can be used as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeaponKind {
    Sword,
    Axe,
    Mace,
    Spear,
    Pickaxe,
    Shovel,
    Hoe,
    /// Everything else, and no item at all.
    #[default]
    Other,
}

/// The items in a slot, or none.
#[java_object(ItemStack)]
pub struct HeldItem;

#[java_object]
impl HeldItem {
    pub fn is_empty(&self) -> bool {
        self.is_empty()
    }

    /// Like `minecraft:diamond`.
    pub fn id(&self) -> String {
        BuiltInRegistries::item()
            .get_key(self.get_item())
            .to_string()
    }

    pub fn count(&self) -> u32 {
        self.get_count()
    }

    /// How much is left of its durability, from 0 to 1. 1 for what does not break.
    pub fn durability(&self, env: &mut Env) -> Result<f32> {
        let stack = self.java();
        let (damage, most) = (stack.get_damage_value(env)?, stack.get_max_damage(env)?);
        Ok(if most > 0 {
            1.0 - damage as f32 / most as f32
        } else {
            1.0
        })
    }

    pub fn weapon_kind(&self, env: &mut Env) -> Result<WeaponKind> {
        let tags = [
            (ItemTags::swords(env)?, WeaponKind::Sword),
            (ItemTags::axes(env)?, WeaponKind::Axe),
            (ItemTags::spears(env)?, WeaponKind::Spear),
            (ItemTags::pickaxes(env)?, WeaponKind::Pickaxe),
            (ItemTags::shovels(env)?, WeaponKind::Shovel),
            (ItemTags::hoes(env)?, WeaponKind::Hoe),
        ];
        let stack = self.java();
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

    pub fn has_knockback(&self, env: &mut Env) -> Result<bool> {
        let knockback = Enchantments::knockback(env)?;
        Ok(enchantment_level(env, self.java(), &knockback)? > 0)
    }

    pub fn has_custom_name(&self, env: &mut Env) -> Result<bool> {
        Ok(!self.java().get_custom_name(env)?.is_null())
    }

    /// Whether the game does not let the player attack with it right after an attack.
    pub fn needs_charge(&self) -> bool {
        self.to::<DataComponentHolder>()
            .has(&DataComponents::minimum_attack_charge())
    }

    /// Whether using it blocks hits.
    pub fn blocks_hits(&self, env: &mut Env) -> Result<bool> {
        let animation = self.java().get_use_animation(env)?;
        let block = ItemUseAnimation::block(env)?;
        Ok(env.is_same_object(&animation, &block)?)
    }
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
            let java = enchantments.get_level(env, &enchantment)?;
            level.set(u32::from_java(env, java)?);
        }
        Ok(found)
    })?;
    Ok(level.get())
}
