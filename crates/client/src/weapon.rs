//! Items as something to attack with; what LiquidBounce's `WeaponItemFacet` knows.

use std::cell::Cell;
use std::cmp::Ordering;

use bindings::java::any;
use bindings::net::minecraft::core::Holder;
use bindings::net::minecraft::core::component::{
    DataComponentGetter, DataComponentHolder, DataComponents,
};
use bindings::net::minecraft::world::InteractionHand;
use bindings::net::minecraft::world::entity::ai::attributes::{Attribute, Attributes};
use bindings::net::minecraft::world::entity::{EquipmentSlot, LivingEntity};
use bindings::net::minecraft::world::item::ItemStack;
use bindings::net::minecraft::world::item::component::ItemAttributeModifiers;
use bindings::net::minecraft::world::item::enchantment::Enchantable;
use bindings::{Env, FromJava, JavaObject, Result, java_object};

use crate::world::{HeldItem, LocalPlayer, WeaponKind};

/// Makes the struct, and reads the enchantments that it has from the game.
macro_rules! enchantments {
    ($($name:ident),* $(,)?) => {
        /// The levels of the enchantments that matter for a weapon, 0 without them.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct WeaponEnchantments {
            $(pub $name: u32,)*
        }

        impl WeaponEnchantments {
            fn set(&mut self, id: &str, level: u32) {
                match id.strip_prefix("minecraft:") {
                    $(Some(stringify!($name)) => self.$name = level,)*
                    _ => {}
                }
            }
        }
    };
}

enchantments! {
    sharpness,
    smite,
    bane_of_arthropods,
    knockback,
    fire_aspect,
    sweeping_edge,
    looting,
    unbreaking,
    mending,
    vanishing_curse,
}

/// An item in the hotbar.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WeaponItem {
    pub kind: WeaponKind,
    /// The damage of the player with the item, without enchantments.
    pub base_damage: f64,
    /// Attacks per second with full damage.
    pub attack_speed: f64,
    pub enchantments: WeaponEnchantments,
    /// How much more damage it takes, 0 for what does not break.
    pub durability: u32,
    /// How good the enchantments are that it gets, 0 if it gets none.
    pub enchantability: u32,
}

impl WeaponItem {
    /// The damage of a hit with sharpness.
    pub fn damage(&self) -> f64 {
        let sharpness = match self.enchantments.sharpness {
            0 => 0.0,
            level => 0.5 * f64::from(level) + 0.5,
        };
        self.base_damage + sharpness
    }

    /// Roughly how much damage it does over time.
    fn estimated_damage(&self) -> f64 {
        /// How likely nothing keeps the player from fighting for a second.
        const UNDISTURBED: f64 = 0.85;

        let WeaponEnchantments {
            smite,
            bane_of_arthropods,
            knockback,
            fire_aspect,
            ..
        } = self.enchantments;
        let wait = (20.0 / self.attack_speed * 0.9).ceil();
        let damage = self.damage() * self.attack_speed * UNDISTURBED.powf(wait / 20.0);
        // Who is knocked back does not hit as often.
        let more = 0.2 * f64::from(smite + bane_of_arthropods + knockback);
        let fire = (f64::from(fire_aspect) * 4.0 - 1.0).max(0.0) * 0.33;
        damage * (1.0 + more) + fire
    }

    /// The worth of the enchantments that do no damage.
    fn secondary_value(&self) -> f64 {
        let levels = &self.enchantments;
        0.05 * f64::from(levels.looting + levels.unbreaking)
            + 0.1 * (f64::from(levels.mending) - f64::from(levels.vanishing_curse))
            + 0.2 * f64::from(levels.sweeping_edge)
            + 0.25 * f64::from(levels.knockback)
    }

    /// Orders weapons from the worst to the best.
    pub fn compare(&self, other: &Self) -> Ordering {
        let is_sword = |item: &Self| item.kind == WeaponKind::Sword;
        self.estimated_damage()
            .total_cmp(&other.estimated_damage())
            .then_with(|| self.secondary_value().total_cmp(&other.secondary_value()))
            .then_with(|| is_sword(self).cmp(&is_sword(other)))
            .then_with(|| self.durability.cmp(&other.durability))
            .then_with(|| self.enchantability.cmp(&other.enchantability))
    }
}

/// What the player could attack with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weapons {
    pub hotbar: [Option<WeaponItem>; 9],
    /// The bare hand.
    pub hand: WeaponItem,
    /// Whether the player falls far enough for the smash attack of a mace.
    pub can_smash: bool,
    /// Whether the player eats or drinks what is in the main hand.
    pub consumes_main_hand: bool,
}

impl Weapons {
    /// Whether an item is better than to fight with nothing.
    pub fn is_useful(&self, item: &WeaponItem) -> bool {
        item.estimated_damage() > self.hand.estimated_damage()
    }
}

#[java_object]
impl LocalPlayer {
    /// What it could attack with.
    pub fn weapons(&self, env: &mut Env) -> Result<Weapons> {
        let player = self.java();
        let damage = BaseAttribute::read(env, player, Attributes::attack_damage)?;
        let speed = BaseAttribute::read(env, player, Attributes::attack_speed)?;
        let inventory = player.get_inventory(env)?;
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
            can_smash: self.can_smash(),
            consumes_main_hand: consumes_main_hand(env, player)?,
        })
    }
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
        bindings::Error: From<E>,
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
        kind: HeldItem::new(env, stack)?.weapon_kind(),
        base_damage,
        attack_speed,
        enchantments: read_enchantments(env, stack)?,
        durability: u32::from_java(env, max_damage - taken)?,
        enchantability: u32::from_java(env, enchantability)?,
    }))
}

fn read_enchantments(env: &mut Env, stack: &ItemStack) -> Result<WeaponEnchantments> {
    let enchantments = stack.get_enchantments(env)?;
    let levels = Cell::new(WeaponEnchantments::default());
    let kinds = enchantments.key_set(env)?;
    any(env, kinds, |env, enchantment| {
        let enchantment = env.cast_local::<Holder>(enchantment)?;
        let level = enchantments.get_level(env, &enchantment)?;
        let id = enchantment.get_registered_name(env)?.to_string();
        let mut read = levels.get();
        read.set(&id, u32::from_java(env, level)?);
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
