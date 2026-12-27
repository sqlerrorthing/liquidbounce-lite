use std::time::Instant;

use configuration::{Color, Config};

use crate::DVec3;
use crate::event::WorldRenderEvent;
use crate::render::{Shape, clock};
use crate::world::Entity;

/// Hearts that go around the target.
#[derive(Config, Debug)]
pub struct Hearts {
    #[config(default = Color::WHITE.with_alpha(180))]
    pub color: Color,
    /// As many as the target has health, instead of always the same number.
    #[config(default = true)]
    pub dynamic_count: bool,
    #[config(range = 1..=32, default = 10)]
    pub heart_count: u32,
    #[config(range = -1.0..=3.0, default = 0.1)]
    pub y_offset: f32,
    #[config(range = 0.05..=1.0, default = 0.15, on_changed = Self::scatter)]
    pub size: f32,
    pub orbit: Orbit,
    /// Hides hearts that are behind something.
    pub can_be_covered: bool,
    /// Where they are around the target.
    #[config(skip)]
    places: Vec<Place>,
    /// The id of the last target.
    #[config(skip)]
    target: Option<i32>,
    /// How red they are after a hit, from 0 to 1.
    #[config(skip)]
    flash: f32,
    /// How much closer to the target they are after a hit.
    #[config(skip)]
    squeeze: f32,
    #[config(skip)]
    last_frame: Option<Instant>,
}

#[derive(Config, Debug)]
pub struct Orbit {
    #[config(range = 0.1..=1.0, default = 0.5)]
    pub radius: f32,
    #[config(range = -360.0..=360.0, default = 35.0, suffix = "deg/s")]
    pub speed: f32,
    /// How much a hit draws the hearts to the target.
    #[config(range = 0.0..=1.0, default = 0.25)]
    pub squeeze_strength: f32,
    #[config(range = 1..=4, default = 2)]
    pub squeeze_speed: u32,
}

/// Where a heart is on the way around the target.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// In degrees, at the start.
    angle: f32,
    /// 0 at the feet, and 1 at the top.
    height: f32,
}

impl Place {
    fn random() -> Self {
        Self {
            angle: fastrand::f32() * 360.0,
            height: fastrand::f32(),
        }
    }

    fn overlaps(self, other: Self, size: f32) -> bool {
        let angle = (self.angle - other.angle).abs();
        angle.min(360.0 - angle) < size * 115.0 && (self.height - other.height).abs() < size * 2.0
    }
}

/// How much is left of a heart.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Heart {
    fill: f32,
    absorption: bool,
}

/// The hearts for `health`, the last of which may not be full.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn hearts(health: f32, absorption: bool) -> impl Iterator<Item = Heart> {
    /// More than the game lets anyone have, but a server may show any number.
    const MOST_HEALTH: f32 = 1024.0;

    let hearts = health.clamp(0.0, MOST_HEALTH) / 2.0;
    let rest = Some(hearts.fract()).filter(|rest| *rest > 0.0);
    let fills = std::iter::repeat_n(1.0, hearts as usize).chain(rest);
    fills.map(move |fill| Heart { fill, absorption })
}

impl Hearts {
    fn scatter(&mut self) {
        self.places.clear();
    }

    /// Finds places for `count` hearts, apart from each other if there is room.
    fn find_places(&mut self, count: usize) {
        for _ in 0..(count * 24).max(64) {
            if self.places.len() >= count {
                return;
            }
            let place = Place::random();
            let is_taken = |other: &Place| other.overlaps(place, self.size);
            if !self.places.iter().any(is_taken) {
                self.places.push(place);
            }
        }
        while self.places.len() < count {
            self.places.push(Place::random());
        }
    }

    /// Lets the last hit fade out.
    fn animate(&mut self, target: &Entity) {
        let now = Instant::now();
        let last = self.last_frame.replace(now).unwrap_or(now);
        let mut seconds = (now - last).as_secs_f32().min(0.25);
        let (id, hurt_time) = (target.id(), target.hurt_time());
        if self.target.replace(id) != Some(id) {
            self.flash = 0.0;
            self.squeeze = 0.0;
            self.scatter();
            seconds = 0.0;
        }
        self.flash = if (8..=10).contains(&hurt_time) {
            1.0
        } else {
            (self.flash - seconds * 3.5).max(0.0)
        };
        let step = seconds * self.orbit.squeeze_strength * 5.0;
        let speed = self.orbit.squeeze_speed;
        self.squeeze = match hurt_time {
            time if (5 + speed..=10).contains(&time) => self.squeeze + step,
            time if (1 + speed..=4 + speed).contains(&time) => (self.squeeze - step).max(0.0),
            _ => 0.0,
        };
    }

    #[allow(clippy::cast_precision_loss)]
    fn of(&self, target: &Entity) -> Vec<Heart> {
        let health = if self.dynamic_count {
            target.health()
        } else {
            self.heart_count as f32 * 2.0
        };
        hearts(health, false)
            .chain(hearts(target.absorption(), true))
            .collect()
    }

    pub(super) fn draw(&mut self, event: &mut WorldRenderEvent, target: &Entity) {
        const ABSORPTION: Color = Color::rgb(255, 214, 72);
        const HIT: Color = Color::rgb(255, 0, 0);

        let hearts = self.of(target);
        self.animate(target);
        self.find_places(hearts.len());

        let height = target.height();
        let feet = target.position_at(event.partial_ticks);
        let turned = clock().as_secs_f64() * f64::from(self.orbit.speed);
        let radius = self.orbit.radius;
        let distance = f64::from((radius - self.squeeze).clamp(0.05, radius));
        let alpha = self.color.a;
        for (heart, place) in hearts.into_iter().zip(&self.places) {
            let (sin, cos) = (f64::from(place.angle) + turned).to_radians().sin_cos();
            let height = f64::from(self.y_offset) + height * f64::from(place.height);
            let center = feet + DVec3::new(cos * distance, height, sin * distance);
            let color = if heart.absorption {
                ABSORPTION.with_alpha(alpha)
            } else {
                self.color
            };
            let color = color.interpolate_to(HIT.with_alpha(alpha), self.flash);
            let mut draw = |fill, color| {
                let heart = Shape::Heart {
                    center,
                    // It looks at the target.
                    right: DVec3::new(-sin, 0.0, cos).as_vec3(),
                    size: self.size,
                    fill,
                    color,
                };
                event.draw(heart.covered(self.can_be_covered));
            };
            draw(1.0, color.with_alpha(alpha / 4));
            draw(heart.fill, color);
        }
    }
}
