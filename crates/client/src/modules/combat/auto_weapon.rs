use std::cmp::Ordering;

use configuration::{Config, MultiChoice};
use events::Ctx;
use module::{Module, handlers, module};

use crate::event::AttackEntityEvent;
use crate::hotbar::SilentHotbar;
use crate::weapon::{WeaponItem, Weapons};
use crate::world::{WeaponKind, World, WorldCtx};

/// The kinds of items to fight with.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponType {
    Any,
    Sword,
    Axe,
    Mace,
    Spear,
    Pickaxe,
    Shovel,
    Hoe,
    /// Whatever has the enchantment, like [`FireAspect`](Self::FireAspect).
    Knockback,
    FireAspect,
}

impl WeaponType {
    fn includes(self, item: &WeaponItem) -> bool {
        match self {
            Self::Any => true,
            Self::Sword => item.kind == WeaponKind::Sword,
            Self::Axe => item.kind == WeaponKind::Axe,
            Self::Mace => item.kind == WeaponKind::Mace,
            Self::Spear => item.kind == WeaponKind::Spear,
            Self::Pickaxe => item.kind == WeaponKind::Pickaxe,
            Self::Shovel => item.kind == WeaponKind::Shovel,
            Self::Hoe => item.kind == WeaponKind::Hoe,
            Self::Knockback => item.enchantments.knockback > 0,
            Self::FireAspect => item.enchantments.fire_aspect > 0,
        }
    }
}

/// What makes one of the preferred weapons the best.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponPriority {
    /// The damage over time, then everything else.
    Default,
    /// The level of the enchantment.
    Knockback,
    /// The damage of a single hit.
    Damage,
    AttackSpeed,
}

/// When to change the weapon.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeOn {
    /// Just before a hit, whoever makes it.
    Attack,
    /// As soon as [`KillAura`](super::KillAura) has a target.
    Target,
}

/// Fights with the best weapon in your hotbar.
#[module(category = Combat)]
#[derive(Debug)]
pub struct AutoWeapon {
    /// With none of them, only shields and smash attacks change the weapon.
    #[config(default = [WeaponType::Sword].into_iter().collect())]
    pub preferred: MultiChoice<WeaponType>,
    pub priority: WeaponPriority,
    /// Takes an axe against those who hold a shield against you.
    #[config(default = true)]
    pub auto_shield_break: bool,
    /// Takes a mace when you fall far enough for its smash attack.
    #[config(default = true)]
    pub auto_mace: bool,
    /// How long to keep the weapon after the last hit.
    #[config(range = 1..=300, default = 20, suffix = "ticks")]
    pub switch_back: u32,
    #[config(default = [ChangeOn::Attack].into_iter().collect())]
    pub change_on: MultiChoice<ChangeOn>,
}

impl Module for AutoWeapon {
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        cx.bus().shared::<SilentHotbar>().release::<Self>();
    }
}

#[handlers]
impl AutoWeapon {
    /// The game tells the server about the slot before it attacks.
    #[on]
    fn change_weapon(&mut self, event: &AttackEntityEvent, cx: &mut Ctx<'_, Self>) {
        let world = cx.world();
        let is_living = || {
            let entity = world.entity(event.entity);
            entity.is_some_and(|entity| entity.status.living)
        };
        if self.change_on.contains(&ChangeOn::Attack) && is_living() {
            let hotbar = cx.bus().shared::<SilentHotbar>();
            self.select(event.entity, &world.weapons(), &world, &hotbar);
        }
    }
}

impl AutoWeapon {
    /// Changes the weapon for an entity that is about to be fought, if
    /// [`change_on`](Self::change_on) wants that.
    pub(super) fn prepare(
        &self,
        target: i32,
        weapons: &Weapons,
        world: &impl World,
        hotbar: &SilentHotbar,
    ) {
        if self.change_on.contains(&ChangeOn::Target) {
            self.select(target, weapons, world, hotbar);
        }
    }

    fn select(&self, target: i32, weapons: &Weapons, world: &impl World, hotbar: &SilentHotbar) {
        if weapons.consumes_main_hand {
            return;
        }
        let is_shielded = self.auto_shield_break && world.blocks_hits(target);
        if let Some((slot, _)) = self.best(weapons, is_shielded) {
            hotbar.select::<Self>(slot, self.switch_back);
        }
    }

    /// Whether it takes an axe against a shield.
    pub fn breaks_shields(&self, weapons: &Weapons) -> bool {
        self.takes(WeaponKind::Axe, weapons, true)
    }

    /// Whether it takes a mace for a smash attack now.
    pub fn smashes(&self, weapons: &Weapons) -> bool {
        weapons.can_smash && self.takes(WeaponKind::Mace, weapons, false)
    }

    fn takes(&self, kind: WeaponKind, weapons: &Weapons, is_shielded: bool) -> bool {
        let slot = self.best(weapons, is_shielded);
        slot.is_some_and(|(_, item)| item.kind == kind)
    }

    /// How fast the weapon of the next hit attacks, if it is only taken for the hit itself:
    /// the cooldown is the one of that weapon then.
    pub fn attack_speed(&self, world: &impl World) -> Option<f64> {
        if !self.change_on.contains(&ChangeOn::Attack) {
            return None;
        }
        let weapons = world.weapons();
        let (_, item) = self.best(&weapons, false)?;
        Some(item.attack_speed)
    }

    /// The weapon to hit someone with, who may hold up a shield, and its slot.
    fn best<'a>(&self, weapons: &'a Weapons, is_shielded: bool) -> Option<Slot<'a>> {
        let slots = || {
            let slots = weapons.hotbar.iter().enumerate();
            slots.filter_map(|(slot, item)| Some((slot, item.as_ref()?)))
        };
        let is_preferred = |item: &WeaponItem| self.preferred.iter().any(|it| it.includes(item));
        // The preferred item that is best in just one regard.
        let best_in = |value: fn(&WeaponItem) -> f64| {
            let preferred = slots().filter(|(_, item)| is_preferred(item));
            first_max(preferred, |a, b| value(a).total_cmp(&value(b)))
        };
        let favourite = match self.priority {
            WeaponPriority::Default => None,
            WeaponPriority::Knockback => best_in(|item| item.enchantments.knockback.into()),
            WeaponPriority::Damage => best_in(WeaponItem::damage),
            WeaponPriority::AttackSpeed => best_in(|item| item.attack_speed),
        };
        let candidates = slots().filter(|(slot, item)| {
            if self.auto_mace && weapons.can_smash {
                // No shield stops a smash attack. What is worse than a hand in a normal fight,
                // as most maces are, is good enough for it.
                return item.kind == WeaponKind::Mace;
            }
            weapons.is_useful(item)
                && if self.auto_shield_break && is_shielded {
                    item.kind == WeaponKind::Axe
                } else if self.priority == WeaponPriority::Default {
                    is_preferred(item)
                } else {
                    favourite.is_some_and(|(favourite, _)| favourite == *slot)
                }
        });
        first_max(candidates, WeaponItem::compare)
    }
}

/// An item and the slot of the hotbar it is in.
type Slot<'a> = (usize, &'a WeaponItem);

/// The greatest item, the first one if there are several.
fn first_max<'a>(
    slots: impl Iterator<Item = Slot<'a>>,
    compare: impl Fn(&WeaponItem, &WeaponItem) -> Ordering,
) -> Option<Slot<'a>> {
    slots.reduce(|best, slot| {
        if compare(slot.1, best.1).is_gt() {
            slot
        } else {
            best
        }
    })
}
