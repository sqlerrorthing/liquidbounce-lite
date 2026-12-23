use std::f32::consts::TAU;

use configuration::{Color, Config};

use super::FightRange;
use crate::DVec3;
use crate::event::WorldRenderEvent;
use crate::render::{Shape, clock, rainbow};
use crate::target::distance_squared;
use crate::world::{AttackRange, Entity, LocalPlayer};

/// What the color of the circle depends on.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndicatorColor {
    /// Whether there is a target.
    Static,
    Rainbow,
    /// How far away the target is.
    Distance,
}

/// Shows on the ground how far you fight.
#[derive(Config, Debug)]
pub struct RangeIndicator {
    pub color_mode: IndicatorColor,
    #[config(default = Color::rgba(255, 50, 50, 80))]
    pub idle_color: Color,
    #[config(default = Color::rgba(50, 255, 50, 80))]
    pub active_color: Color,

    #[config(default = true)]
    pub outline: bool,
    #[config(default = Color::rgba(255, 255, 255, 120))]
    pub outline_color: Color,

    pub pulse_animation: bool,
    #[config(range = 0.5..=5.0, default = 2.0)]
    pub pulse_speed: f32,
    #[config(range = 0.05..=0.5, default = 0.15)]
    pub pulse_intensity: f32,

    /// Goes from one color to the other one bit by bit.
    #[config(default = true)]
    pub fade_animation: bool,
    #[config(range = 0.01..=0.5, default = 0.1)]
    pub fade_speed: f32,

    /// How far you hit through walls.
    #[config(default = Color::rgba(255, 165, 0, 0))]
    pub wall_range_color: Color,
    /// How far away you aim already.
    #[config(default = Color::rgba(100, 100, 255, 0))]
    pub scan_range_color: Color,
    /// How far the target usually hits.
    #[config(default = Color::rgba(255, 0, 0, 0))]
    pub opponent_range_color: Color,

    #[config(default = true)]
    pub hide_when_dead: bool,
    #[config(default = true)]
    pub hide_when_spectator: bool,
    pub hide_in_vehicle: bool,
    /// Hides it while an open inventory keeps you from fighting.
    #[config(default = true)]
    pub respect_inventory_setting: bool,
    /// Hides what is behind something.
    pub can_be_covered: bool,
    /// How much of the active color it has, from 0 to 1.
    #[config(skip)]
    activity: f32,
}

/// How far the player fights.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ranges {
    attack: AttackRange,
    walls: f64,
    scan: f64,
}

impl Ranges {
    pub(super) fn of(range: &mut FightRange, player: &LocalPlayer) -> Self {
        Self {
            attack: range.attack_range(player),
            walls: range.through_walls_range,
            scan: range.scan_range(range.reach(player)),
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
impl RangeIndicator {
    /// Whether an inventory hides it that also stops fights.
    pub(super) fn hides_in_inventory(&self, player: &LocalPlayer) -> bool {
        self.respect_inventory_setting && (player.inventory_open || player.chest_open)
    }

    pub(super) fn draw(
        &mut self,
        event: &mut WorldRenderEvent,
        player: &LocalPlayer,
        Ranges {
            attack,
            walls,
            scan,
        }: Ranges,
        target: Option<&Entity>,
    ) {
        /// How far players hit without anything special.
        const PLAYER_RANGE: f32 = 3.0;

        if self.hide_when_dead && player.dead
            || self.hide_when_spectator && player.spectator
            || self.hide_in_vehicle && player.in_vehicle
        {
            return;
        }
        let max = attack.max as f32;
        let pulse = if self.pulse_animation {
            let phase = clock().as_secs_f32() * self.pulse_speed * TAU;
            phase.sin() * self.pulse_intensity * max
        } else {
            0.0
        };
        let distance = target.map(|target| distance_squared(player, target).sqrt() as f32);
        let color = self.color(distance.map(|distance| distance / max));

        // Not in the ground.
        let center = player.position_at(event.partial_ticks) + DVec3::Y * 0.001;
        let mut draw = |radius: f32, hole: f32, color: Color, outline_alpha: u8| {
            self.draw_circle(event, center, radius, hole, color, outline_alpha);
        };
        draw(max + pulse, attack.min as f32, color, 255);
        if self.wall_range_color.a > 0 && walls < attack.max {
            draw(walls as f32 + pulse / 2.0, 0.0, self.wall_range_color, 80);
        }
        if self.scan_range_color.a > 0 {
            draw(scan as f32, 0.0, self.scan_range_color, 60);
        }
        if self.opponent_range_color.a > 0 && target.is_some() {
            draw(PLAYER_RANGE, 0.0, self.opponent_range_color, 100);
        }
    }

    /// The color for a target at `distance`, where 1 is the end of the range.
    fn color(&mut self, distance: Option<f32>) -> Color {
        let activity = if distance.is_some() { 1.0 } else { 0.0 };
        if self.fade_animation {
            self.activity += (activity - self.activity) * self.fade_speed;
        } else {
            self.activity = activity;
        }
        let (idle, active) = (self.idle_color, self.active_color);
        match self.color_mode {
            IndicatorColor::Static => idle.interpolate_to(active, self.activity),
            IndicatorColor::Rainbow => rainbow().with_alpha(127),
            IndicatorColor::Distance => {
                let distance = distance.unwrap_or(1.0).clamp(0.0, 1.0);
                active.interpolate_to(idle, distance)
            }
        }
    }

    fn draw_circle(
        &self,
        event: &mut WorldRenderEvent,
        center: DVec3,
        radius: f32,
        hole: f32,
        color: Color,
        outline_alpha: u8,
    ) {
        if radius <= 0.0 {
            return;
        }
        let hole = hole.clamp(0.0, radius);
        let disk = Shape::Disk {
            center,
            radius,
            hole,
            inner_color: Color::TRANSPARENT,
            outer_color: color,
        };
        event.draw(disk.covered(self.can_be_covered));
        if !self.outline {
            return;
        }
        for radius in [radius, hole] {
            let circle = Shape::Circle {
                // Not in the disk.
                center: center + DVec3::Y * 0.001,
                radius,
                color: self.outline_color.with_alpha(outline_alpha),
            };
            if radius > 0.0 {
                event.draw(circle.covered(self.can_be_covered));
            }
        }
    }
}
