use std::ops::RangeInclusive;
use std::sync::OnceLock;
use std::time::Instant;

use configuration::Config;

use super::scene::Scene;
use crate::clicking::{ClickPlan, ClickRate, ClickTechnique};
use crate::math::random;
use crate::world::{WeaponKind, World};

/// How long to wait for the attack cooldown.
#[derive(Config, Debug)]
pub struct ItemCooldown {
    /// Which part of it has to be over, 1 for the full damage. Another one of these is chosen
    /// after every attack.
    #[config(range = 0.0..=2.0, default = 1.0..=1.0, on_changed = Self::roll)]
    pub minimum: RangeInclusive<f32>,
    /// Does not wait to break a shield with an axe.
    #[config(default = true)]
    pub ignore_on_shield_break: bool,
    /// Does not wait for the smash attack of a mace.
    #[config(default = true)]
    pub ignore_on_mace_smash: bool,
    /// Does not wait if the target gets out of reach until then.
    #[config(default = true)]
    pub ignore_when_exiting_range: bool,
    #[config(skip)]
    next: Option<f32>,
}

impl ItemCooldown {
    fn roll(&mut self) {
        self.next = None;
    }

    /// Whether the player may attack in so many ticks.
    fn is_over_in(&mut self, ticks: i32, scene: &Scene) -> bool {
        let next = *self.next.get_or_insert_with(|| random(&self.minimum));
        let weapon = &scene.player.weapon;
        let breaks_shield = || {
            let target = scene.target();
            weapon.kind == WeaponKind::Axe && target.is_some_and(|t| scene.world.blocks_hits(t.id))
        };
        let loses_target = || u32::try_from(ticks).is_ok_and(|t| scene.loses_target_in(t + 1));
        scene.cooldown_progress(ticks) >= next
            || self.ignore_on_shield_break && breaks_shield()
            || self.ignore_on_mace_smash && weapon.smashes
            || self.ignore_when_exiting_range && loses_target()
    }
}

/// When to click; LiquidBounce's `Clicker` for the key that attacks.
#[derive(Config, Debug)]
pub struct Clicker {
    pub technique: ClickTechnique,
    /// Clicks per second.
    #[config(range = 1..=30, default = 11..=14, suffix = "clicks")]
    pub cps: RangeInclusive<u32>,
    #[config(range = 1..=5, default = 2, suffix = "clicks")]
    pub max_per_tick: usize,
    pub item_cooldown: ItemCooldown,
    /// Waits after a miss, as the game makes the user do.
    #[config(default = true)]
    pub miss_cooldown: bool,
    #[config(skip)]
    plan: ClickPlan,
    #[config(skip)]
    pub(super) ticks_since_last_click: u32,
}

impl Clicker {
    pub(super) fn tick(&mut self) {
        static START: OnceLock<Instant> = OnceLock::new();

        self.ticks_since_last_click = self.ticks_since_last_click.saturating_add(1);
        let rate = ClickRate {
            technique: self.technique,
            cps: self.cps.clone(),
            max_per_tick: self.max_per_tick,
        };
        let now = START.get_or_init(Instant::now).elapsed().as_millis();
        self.plan
            .tick(i64::try_from(now).unwrap_or(i64::MAX), &rate);
    }

    /// The user clicked, which counts as one of the clicks.
    pub(super) fn clicked_by_user(&mut self) {
        self.plan.clicked_by_user();
    }

    /// How many clicks there are in so many ticks; 0 is this one.
    fn clicks_in(&mut self, ticks: u32, scene: &Scene) -> usize {
        match self.plan.clicks_in(ticks) {
            0 => usize::from(self.fills_up_in(ticks, scene)),
            clicks => clicks,
        }
    }

    /// Whether the cooldown is over in exactly so many ticks: there is always a click then.
    fn fills_up_in(&mut self, ticks: u32, scene: &Scene) -> bool {
        let ticks = ticks.cast_signed();
        scene.player.has_cooldown
            && self.item_cooldown.is_over_in(ticks, scene)
            && !self.item_cooldown.is_over_in(ticks - 1, scene)
    }

    pub(super) fn will_click_in(&mut self, ticks: u32, scene: &Scene) -> bool {
        self.clicks_in(ticks, scene) > 0
    }

    /// Whether nothing speaks against a click now, if there is one.
    fn is_ready(&mut self, scene: &Scene) -> bool {
        (!self.miss_cooldown || scene.player.miss_time == 0)
            && self.item_cooldown.is_over_in(0, scene)
    }

    /// Whether there is a click now that hits.
    pub(super) fn can_click(&mut self, scene: &Scene) -> bool {
        self.will_click_in(0, scene) && self.is_ready(scene)
    }

    /// Makes the clicks of this tick. `click` returns whether it did something.
    pub(super) fn click(&mut self, scene: &mut Scene, mut click: impl FnMut(&mut Scene) -> bool) {
        loop {
            let clicks = self.clicks_in(0, scene);
            if !self.plan.take(clicks) {
                break;
            }
            // Like in the game, a click that comes too early is lost.
            if self.is_ready(scene) && click(scene) {
                self.item_cooldown.roll();
                self.ticks_since_last_click = 0;
            }
        }
    }
}
