//! Chooses the point of an entity to aim at.

use std::ops::RangeInclusive;

use configuration::{Config, MultiChoice, Toggleable};

use crate::DVec3;
use crate::aabb::{Aabb, visible_points};
use crate::math::{chance, gaussian, random};
use crate::world::Entity;

/// A point to aim at, and the box around it that has to be hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AimPoint {
    pub position: DVec3,
    pub hitbox: Aabb,
}

impl AimPoint {
    /// The point of the box that is closest to `position`.
    fn new(position: DVec3, hitbox: Aabb) -> Self {
        Self {
            position: hitbox.nearest_point(position),
            hitbox,
        }
    }
}

/// A third of an entity.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxPart {
    Head,
    Body,
    Feet,
}

impl BoxPart {
    fn contains(self, hitbox: &Aabb, point: DVec3) -> bool {
        let third = hitbox.size().y / 3.0;
        let (head, feet) = (hitbox.max.y - third, hitbox.min.y + third);
        match self {
            Self::Head => point.y > head,
            Self::Body => (feet..=head).contains(&point.y),
            Self::Feet => point.y < feet,
        }
    }
}

/// How far from the point that is closest to the eyes to stay.
#[derive(Config, Debug)]
pub struct ExemptBestHitVector {
    #[config(range = 0.0..=1.0, default = 0.2, suffix = "blocks")]
    pub vertical: f64,
    #[config(range = 0.0..=1.0, default = 0.1, suffix = "blocks")]
    pub horizontal: f64,
}

/// Other values while the target is hurt.
#[derive(Config, Debug)]
pub struct DynamicOffset {
    #[config(range = 0..=10, default = 10)]
    pub hurt_time: u32,
    /// Adds so many times the speed of the player to the offset.
    #[config(range = 0.0..=10.0, suffix = "x")]
    pub yaw_factor: f64,
    #[config(range = 0.0..=10.0, suffix = "x")]
    pub pitch_factor: f64,
    #[config(range = 0.01..=1.0, default = 0.5..=0.75)]
    pub speed: RangeInclusive<f32>,
    #[config(range = 0.01..=0.1, default = 0.1)]
    pub tolerance: f64,
}

/// Aims next to the point, at random like someone who moves a mouse.
#[derive(Config, Debug)]
pub struct GaussianOffset {
    /// How far to the sides. There is no offset while this one or the other is 0.
    #[config(range = 0.0..=1.0, default = 0.0..=0.0)]
    pub yaw_offset: RangeInclusive<f32>,
    #[config(range = 0.0..=1.0, default = 0.0..=0.0)]
    pub pitch_offset: RangeInclusive<f32>,
    /// How likely another offset is chosen once this one is reached.
    #[config(range = 0..=100, default = 100, suffix = "%")]
    pub chance: u32,
    /// Which part of the way to the next offset to go in each tick.
    #[config(range = 0.01..=1.0, default = 0.1..=0.2)]
    pub speed: RangeInclusive<f32>,
    /// How close counts as reached.
    #[config(range = 0.01..=0.1, default = 0.05)]
    pub tolerance: f64,
    pub dynamic: Toggleable<DynamicOffset>,
    #[config(skip)]
    current: DVec3,
    #[config(skip)]
    goal: DVec3,
}

impl GaussianOffset {
    fn process(&mut self, point: AimPoint, hurt_time: u32, player_speed: f64) -> AimPoint {
        if *self.yaw_offset.end() > 0.0 && *self.pitch_offset.end() > 0.0 && self.chance > 0 {
            self.update(hurt_time, player_speed);
        }
        AimPoint {
            position: point.position + self.current,
            hitbox: point.hitbox.translated(self.current),
        }
    }

    fn update(&mut self, hurt_time: u32, player_speed: f64) {
        /// What people miss by, as measured by the authors of LiquidBounce.
        const MEAN: DVec3 = DVec3::new(
            0.009_422_738_610_371_09,
            -0.300_750_780_075_959_23,
            0.013_282_929_419_023_442,
        );
        const DEVIATION: DVec3 = DVec3::new(
            0.233_198_375_282_013_48,
            0.349_243_710_908_171_8,
            0.244_537_086_454_603_87,
        );

        let dynamic = &self.dynamic.inner;
        let is_dynamic = self.dynamic.enabled && hurt_time >= dynamic.hurt_time;
        let (tolerance, speed) = if is_dynamic {
            (dynamic.tolerance, &dynamic.speed)
        } else {
            (self.tolerance, &self.speed)
        };
        if !(self.current - self.goal)
            .abs()
            .cmple(DVec3::splat(tolerance))
            .all()
        {
            for axis in 0..3 {
                let way = self.goal[axis] - self.current[axis];
                self.current[axis] += way * f64::from(random(speed));
            }
        } else if chance(self.chance) {
            let moved = |factor: f64| {
                if is_dynamic {
                    player_speed * factor
                } else {
                    0.0
                }
            };
            let yaw = f64::from(random(&self.yaw_offset)) + moved(dynamic.yaw_factor);
            let pitch = f64::from(random(&self.pitch_offset)) + moved(dynamic.pitch_factor);
            let miss = MEAN + DEVIATION * DVec3::new(gaussian(), gaussian(), gaussian());
            self.goal = miss * DVec3::new(yaw, pitch, yaw);
        }
    }
}

/// Keeps aiming at a point until the next one is far enough away.
#[derive(Config, Debug)]
pub struct LazyPoint {
    #[config(range = 0.01..=0.4, default = 0.1..=0.2, suffix = "m", on_changed = Self::roll)]
    pub threshold: RangeInclusive<f32>,
    #[config(skip)]
    current: Option<AimPoint>,
    #[config(skip)]
    current_threshold: Option<f32>,
}

impl LazyPoint {
    fn roll(&mut self) {
        self.current_threshold = None;
    }

    fn process(&mut self, point: AimPoint) -> AimPoint {
        let current = *self.current.get_or_insert(point);
        let threshold = *self
            .current_threshold
            .get_or_insert_with(|| random(&self.threshold));
        if point.position.distance(current.position) < f64::from(threshold) {
            return current;
        }
        self.current = Some(point);
        self.current_threshold = None;
        point
    }
}

/// Aims at where the point was some ticks ago.
#[derive(Config, Debug)]
pub struct DelayedPoint {
    #[config(range = 0..=5, default = 2..=4, suffix = "ticks", on_changed = Self::roll)]
    pub delay: RangeInclusive<u32>,
    #[config(skip)]
    current: Option<AimPoint>,
    /// The ticks until the point is updated.
    #[config(skip)]
    left: Option<u32>,
}

impl DelayedPoint {
    fn roll(&mut self) {
        self.left = None;
    }

    fn process(&mut self, point: AimPoint) -> AimPoint {
        let current = *self.current.get_or_insert(point);
        if current == point {
            return point;
        }
        let left = self
            .left
            .get_or_insert_with(|| fastrand::u32(self.delay.clone()));
        *left = left.saturating_sub(1);
        if *left == 0 {
            // From the next tick on.
            self.current = Some(point);
            self.left = None;
        }
        current
    }
}

/// Where on an entity to aim: at the point that is closest to the eyes, unless the user wants
/// something else. LiquidBounce's `PointTracker`.
#[derive(Config, Debug)]
pub struct PointTracker {
    /// Parts of the entity not to aim at.
    pub exempt_box_parts: MultiChoice<BoxPart>,
    pub exempt_best_hit_vector: Toggleable<ExemptBestHitVector>,
    pub gaussian: Toggleable<GaussianOffset>,
    pub lazy: Toggleable<LazyPoint>,
    pub delay: Toggleable<DelayedPoint>,
}

impl PointTracker {
    /// The point for someone at `eyes`. `player_speed` is how far the player moves in a
    /// tick, not counting up and down.
    pub fn find(&mut self, eyes: DVec3, entity: &Entity, player_speed: f64) -> AimPoint {
        let hitbox = entity.hitbox();
        let points = visible_points(eyes, &hitbox, 128).unwrap_or_default();
        let nearest = |points: &mut dyn Iterator<Item = DVec3>| {
            points.min_by(|a, b| {
                let distance = |point: &DVec3| eyes.distance_squared(*point);
                distance(a).total_cmp(&distance(b))
            })
        };
        let best =
            nearest(&mut points.iter().copied()).unwrap_or_else(|| hitbox.nearest_point(eyes));
        let position = nearest(
            &mut points
                .iter()
                .copied()
                .filter(|point| !self.is_exempt(&hitbox, best, *point)),
        );

        let mut point = AimPoint::new(position.unwrap_or(best), hitbox);
        if self.delay.enabled {
            point = self.delay.inner.process(point);
        }
        if self.lazy.enabled {
            point = self.lazy.inner.process(point);
        }
        if self.gaussian.enabled {
            let gaussian = &mut self.gaussian.inner;
            point = gaussian.process(point, entity.hurt_time(), player_speed);
        }
        point
    }

    fn is_exempt(&self, hitbox: &Aabb, best: DVec3, point: DVec3) -> bool {
        let to_best = (point - best).abs();
        let near_best = &self.exempt_best_hit_vector;
        self.exempt_box_parts
            .iter()
            .any(|part| part.contains(hitbox, point))
            || near_best.enabled
                && to_best.x.hypot(to_best.z) < near_best.inner.horizontal
                && to_best.y < near_best.inner.vertical
    }
}
