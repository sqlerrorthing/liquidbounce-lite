use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use configuration::{Color, Config, Modes};
use module::handlers;

use super::scene::Scene;
use crate::action::{ActionCtx, PlayerAction};
use crate::event::{AttackEntityEvent, WorldRenderEvent};
use crate::math::random;
use crate::render::{Shape, rainbow};
use crate::target::distance_squared;
use crate::world::{Crosshair, Entity};
use crate::{Aabb, DVec3, Rotation};

/// A box where the hit would have been.
#[derive(Config, Debug)]
pub struct FailBox {
    #[config(range = 1..=10, default = 4, suffix = "secs")]
    pub fade: u32,
    #[config(default = Color::rgb(255, 179, 72))]
    pub color: Color,
    /// Goes through all colors instead.
    pub rainbow: bool,
}

/// The sound of a button.
#[derive(Config, Debug)]
pub struct FailSound {
    #[config(range = 0.0..=100.0, default = 50.0, suffix = "%")]
    pub volume: f32,
    #[config(range = 0.0..=2.0, default = 0.8)]
    pub pitch: f32,
}

/// How to tell you about a miss.
#[derive(Config, Debug)]
pub enum NotifyWhenFail {
    None,
    #[config(default)]
    Box(FailBox),
    Sound(FailSound),
}

/// Swings at enemies that are a little too far away, as someone does who cannot tell.
#[derive(Config, Debug)]
pub struct FailSwing {
    /// How much too far.
    #[config(
        range = 0.0..=10.0,
        default = 2.5..=3.0,
        suffix = "blocks",
        on_changed = Self::roll
    )]
    pub additional_range: RangeInclusive<f32>,
    pub notify_when_fail: Modes<NotifyWhenFail>,
    /// One of the [`additional_range`](Self::additional_range), until the next attack.
    #[config(skip)]
    addition: Option<f32>,
    /// The misses to show, and when they were.
    #[config(skip)]
    misses: Vec<(DVec3, Instant)>,
}

impl FailSwing {
    /// How much too far enemies may be now.
    pub(super) fn addition(&mut self) -> f64 {
        let roll = || random(&self.additional_range);
        f64::from(*self.addition.get_or_insert_with(roll))
    }

    /// Where a swing misses `target`, or else the closest enemy. `None` if there is nobody,
    /// or if it would hit somebody.
    pub(super) fn find_miss(
        &mut self,
        target: Option<i32>,
        rotation: Rotation,
        is_enemy: impl Fn(&Entity) -> bool,
        scene: &Scene,
    ) -> Option<DVec3> {
        let distance_squared = |entity: &Entity| distance_squared(&scene.player, entity);
        let entity = match target {
            Some(target) => scene.entity(target),
            None => scene
                .entities
                .values()
                .filter(|entity| is_enemy(entity))
                .min_by(|a, b| distance_squared(a).total_cmp(&distance_squared(b))),
        }?;
        let range = scene.reach.range + self.addition();
        if distance_squared(entity) > range * range
            || !matches!(scene.player.crosshair(), Crosshair::Block | Crosshair::Miss)
        {
            return None;
        }
        let eyes = scene.player.eyes();
        let distance = eyes.distance(entity.hitbox().center());
        Some(eyes + rotation.direction_vector() * distance)
    }

    /// Tells the user about a miss.
    pub(super) fn notify(&mut self, miss: DVec3, cx: &impl ActionCtx) {
        match self.notify_when_fail.get() {
            NotifyWhenFail::None => {}
            NotifyWhenFail::Box(_) => self.misses.push((miss, Instant::now())),
            NotifyWhenFail::Sound(sound) => cx.act(PlayerAction::PlayClick {
                volume: sound.volume / 100.0,
                pitch: sound.pitch,
            }),
        }
    }

    pub(super) fn forget_misses(&mut self) {
        self.misses.clear();
    }
}

#[handlers]
impl FailSwing {
    #[on(AttackEntityEvent)]
    fn roll(&mut self) {
        self.addition = None;
    }

    /// Shows the misses, which fade out.
    #[on]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn draw(&mut self, event: &mut WorldRenderEvent) {
        const SIZE: f64 = 0.05;

        let NotifyWhenFail::Box(settings) = self.notify_when_fail.get() else {
            self.misses.clear();
            return;
        };
        let time = Duration::from_secs(settings.fade.into());
        self.misses.retain(|(_, start)| start.elapsed() < time);
        let color = if settings.rainbow {
            rainbow()
        } else {
            settings.color
        };
        for (corner, start) in &self.misses {
            let left = 1.0 - start.elapsed().div_duration_f32(time);
            let color = color.with_alpha((left * 255.0) as u8);
            let area = Aabb::new(*corner, *corner + SIZE);
            event.draw(Shape::Box { area, color });
            event.draw(Shape::BoxOutline { area, color });
        }
    }
}
