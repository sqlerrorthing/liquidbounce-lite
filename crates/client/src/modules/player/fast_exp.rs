use std::ops::RangeInclusive;

use configuration::{Config, Modes, Toggleable};
use events::Ctx;
use module::{Bind, BindAction, Module, handlers, module};

use crate::Rotation;
use crate::action::{ActionCtx, PlayerAction};
use crate::combat::CombatManager;
use crate::event::{EquipmentEvent, WorldChangeEvent};
use crate::hotbar::SilentHotbar;
use crate::item::{Equipment, HandSlot, ItemKind, Stack};
use crate::rotation::{RequestPriority, RotationConfig, RotationCtx};

/// How much durability a point of experience repairs.
const REPAIR_RATE: u32 = 2;

/// A bottle has 3 to 11 points of experience, 7 on average.
const EXPERIENCE_PER_BOTTLE: u32 = 7;

/// How long to wait for the experience of the last bottles. If there is little, it may be
/// gone before anyone sees it.
const EXPERIENCE_TIMEOUT: u32 = 10;

/// Looks at the ground to throw.
#[derive(Config, Debug)]
pub struct Rotate {
    pub rotations: RotationConfig,
}

/// Throws no more bottles than the items need.
#[derive(Config, Debug, Clone, Copy)]
pub struct NoWaste {
    /// Starts when an item has this durability or less.
    #[config(range = 0..=2048, default = 64)]
    pub min_durability_to_start_repair: u32,
    /// Throws more bottles if an item still has this durability or less after a repair,
    /// as some of the experience got lost.
    #[config(range = 1..=100, default = 85, suffix = "%")]
    pub max_durability_to_continue_repair: u32,
}

#[derive(Config, Debug, Clone)]
pub struct NormalThrow {
    #[config(range = 0.5..=10.0, default = 2.0..=3.0, suffix = "ticks")]
    pub ticks_per_item: RangeInclusive<f32>,
}

#[derive(Config, Debug, Clone)]
pub struct FastThrow {
    #[config(range = 0.5..=16.0, default = 3.0..=5.0, suffix = "items")]
    pub items_per_tick: RangeInclusive<f32>,
}

#[derive(Config, Debug, Clone)]
pub enum ThrowMode {
    Normal(NormalThrow),
    Fast(FastThrow),
}

impl ThrowMode {
    /// How many bottles to throw at a time; what is left of one adds up.
    fn next_items(&self) -> f32 {
        let random = |range: &RangeInclusive<f32>| {
            range.start() + fastrand::f32() * (range.end() - range.start())
        };
        match self {
            Self::Normal(mode) => 1.0 / random(&mode.ticks_per_item),
            Self::Fast(mode) => random(&mode.items_per_tick),
        }
    }
}

/// What the module waits for. Each is checked from the tick after it was set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Idle,
    /// Experience that is on its way may be enough, so it comes first. Then up to
    /// `bottles` are thrown.
    ExperienceBefore { bottles: u32 },
    /// The server has to know that the player looks at the ground.
    Rotation,
    /// The experience of the last bottle has to appear.
    ExperienceAfter { ticks: u32 },
    /// It has to reach the player.
    Absorption,
}

/// Repairs your armor with experience bottles.
#[module(
    category = Player,
    bind = Bind::NONE.with_action(BindAction::Hold),
    disable_on_quit
)]
#[derive(Debug)]
pub struct FastExp {
    #[config(default = Toggleable::enabled(Rotate::default()))]
    pub rotate: Toggleable<Rotate>,
    #[config(default = Toggleable::enabled(NoWaste::default()))]
    pub no_waste: Toggleable<NoWaste>,
    pub throw_mode: Modes<ThrowMode>,
    /// For how long to stop attacks.
    #[config(range = 0..=40, suffix = "ticks")]
    pub combat_pause_time: u32,
    /// For how long to keep the bottles selected.
    #[config(range = 0..=40, default = 0..=0, suffix = "ticks")]
    pub slot_reset_delay: RangeInclusive<u32>,
    #[config(skip)]
    step: Step,
    #[config(skip)]
    bottles_required: u32,
    #[config(skip)]
    bottles_used: u32,
    #[config(skip)]
    items_to_throw: f32,
    #[config(skip)]
    repairing: bool,
}

impl Module for FastExp {
    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.cancel();
        self.items_to_throw = 0.0;
    }
}

#[handlers]
impl FastExp {
    #[on]
    fn repair(&mut self, event: &EquipmentEvent, cx: &mut Ctx<'_, Self>) {
        let slot = event.equipment.find(ItemKind::ExperienceBottle);
        let Some(slot) = slot.filter(|_| !event.dead) else {
            self.cancel();
            return;
        };
        self.step = self.advance(event, slot, cx);
        // An open container only stops the next bottles.
        if self.step == Step::Idle && !event.container_open {
            self.step = self.start(&event.equipment, slot, event, cx);
        }
    }

    #[on(WorldChangeEvent)]
    fn world_changed(&mut self) {
        self.cancel();
    }
}

impl FastExp {
    fn cancel(&mut self) {
        self.step = Step::Idle;
        self.reset_bottles();
        self.repairing = false;
    }

    fn reset_bottles(&mut self) {
        self.bottles_required = 0;
        self.bottles_used = 0;
    }

    fn start(
        &mut self,
        equipment: &Equipment,
        slot: HandSlot,
        event: &EquipmentEvent,
        cx: &Ctx<'_, Self>,
    ) -> Step {
        if !self.no_waste.enabled {
            return self.prepare(event, slot, cx);
        }
        match self.required_bottles(equipment, slot) {
            0 => {
                self.reset_bottles();
                Step::Idle
            }
            bottles => Step::ExperienceBefore { bottles },
        }
    }

    /// Goes on with what was started in an earlier tick.
    fn advance(&mut self, event: &EquipmentEvent, slot: HandSlot, cx: &Ctx<'_, Self>) -> Step {
        match self.step {
            Step::Idle => Step::Idle,
            Step::ExperienceBefore { bottles } => {
                if !self.repairing && event.experience_coming {
                    return self.step;
                }
                self.repairing = true;
                self.bottles_required = self.bottles_required.max(bottles);
                self.prepare(event, slot, cx)
            }
            Step::Rotation => {
                let down = Rotation::new(event.view.rotation.yaw, 90.0);
                cx.rotate(
                    self.rotate.rotations.target(down),
                    RequestPriority::IMPORTANT_FOR_USAGE_3,
                );
                let pitch = cx.rotations().server().pitch;
                if pitch <= 85.0 {
                    return Step::Rotation;
                }
                self.throw(event, slot, pitch, cx)
            }
            Step::ExperienceAfter { ticks } => {
                let ticks = ticks + 1;
                if event.experience_coming || ticks >= EXPERIENCE_TIMEOUT {
                    Step::Absorption
                } else {
                    Step::ExperienceAfter { ticks }
                }
            }
            Step::Absorption if event.experience_coming => Step::Absorption,
            Step::Absorption => {
                self.reset_bottles();
                Step::Idle
            }
        }
    }

    fn prepare(&mut self, event: &EquipmentEvent, slot: HandSlot, cx: &Ctx<'_, Self>) -> Step {
        cx.bus()
            .shared::<CombatManager>()
            .pause_for_at_least(self.combat_pause_time);
        if self.rotate.enabled {
            Step::Rotation
        } else {
            self.throw(event, slot, 90.0, cx)
        }
    }

    fn throw(
        &mut self,
        event: &EquipmentEvent,
        slot: HandSlot,
        pitch: f32,
        cx: &Ctx<'_, Self>,
    ) -> Step {
        self.items_to_throw += self.throw_mode.next_items();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bottles = self.items_to_throw as u32;
        self.items_to_throw = self.items_to_throw.fract();

        let looks = cx.rotations().current().unwrap_or(event.view.rotation);
        for _ in 0..bottles {
            if let HandSlot::Hotbar(slot) = slot {
                let ticks = fastrand::u32(self.slot_reset_delay.clone());
                cx.bus()
                    .shared::<SilentHotbar>()
                    .select::<Self>(slot, ticks);
            }
            cx.act(PlayerAction::UseItem {
                hand: slot.hand(),
                rotation: Some(Rotation::new(looks.yaw, pitch)),
            });
        }
        if !self.no_waste.enabled {
            return Step::Idle;
        }
        self.bottles_used += bottles;
        if self.bottles_used > 0 && self.bottles_used >= self.bottles_required {
            Step::ExperienceAfter { ticks: 0 }
        } else {
            Step::Idle
        }
    }

    /// About how many bottles repair the armor and the item in the other hand, 0 if they
    /// are good enough.
    fn required_bottles(&mut self, equipment: &Equipment, slot: HandSlot) -> u32 {
        let other_hand = match slot {
            HandSlot::OffHand => equipment.main_hand,
            HandSlot::Hotbar(_) => equipment.off_hand,
        };
        let items = || {
            let items = equipment.armor.iter().chain([&other_hand]);
            items.filter(|stack| stack.mending)
        };
        if self.bottles_used == 0 {
            // Between two repairs, or before the first one.
            let needs_repair = |stack: &Stack| {
                if self.repairing {
                    100 * stack.durability()
                        <= self.no_waste.max_durability_to_continue_repair * stack.max_damage
                } else {
                    stack.durability() <= self.no_waste.min_durability_to_start_repair
                }
            };
            if !items().any(needs_repair) {
                self.repairing = false;
                return 0;
            }
        }
        let damage: u32 = items().map(|stack| stack.damage).sum();
        let bottles = damage / REPAIR_RATE / EXPERIENCE_PER_BOTTLE;
        bottles.min(equipment.stack(slot).count)
    }
}
