//! Items as something to attack with; what LiquidBounce's `WeaponItemFacet` knows.

use std::cmp::Ordering;

use crate::world::WeaponKind;

/// The levels of the enchantments that matter for a weapon, 0 without them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponEnchantments {
    pub sharpness: u32,
    pub smite: u32,
    pub bane_of_arthropods: u32,
    pub knockback: u32,
    pub fire_aspect: u32,
    pub sweeping_edge: u32,
    pub looting: u32,
    pub unbreaking: u32,
    pub mending: u32,
    pub vanishing_curse: u32,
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
