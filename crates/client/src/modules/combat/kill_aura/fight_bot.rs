use configuration::{Config, MultiChoice, Toggleable};
use module::handlers;

use super::scene::Scene;
use crate::event::{AutoJumpEvent, SprintEvent, SprintSource};
use crate::math::wrap_degrees;
use crate::world::{Entity, Level, Shapes};
use crate::{DVec3, MovementKeys, Rotation};

/// How close to its goal the bot stops.
const GOAL_RADIUS: f64 = 0.7;
/// Where the void begins.
const VOID: f64 = -64.0;

/// What the bot does by itself while it walks.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoMove {
    /// Jumps when it runs into something.
    Jump,
    /// Stays above the water.
    Swim,
    Sprint,
}

/// Whom the bot goes to.
#[derive(Config, Debug)]
pub struct TargetFilter {
    #[config(range = 10.0..=100.0, default = 50.0, suffix = "blocks")]
    pub range: f64,
    #[config(default = true)]
    pub visible_only: bool,
    /// Nobody who has no ground below.
    #[config(default = true)]
    pub not_when_void: bool,
}

/// Follows a player instead.
#[derive(Config, Debug)]
pub struct Leader {
    pub username: String,
    /// How close to stay.
    #[config(range = 2.0..=10.0, default = 5.0, suffix = "blocks")]
    pub radius: f64,
}

/// Walks to the target, and around it to where it does not look.
#[derive(Config, Debug)]
pub struct FightBot {
    pub auto: MultiChoice<AutoMove>,
    /// How far away the target can hit you.
    #[config(range = 0.1..=10.0, default = 3.0, suffix = "blocks")]
    pub opponent_range: f64,
    /// How far next to you the target may look and still be a danger.
    #[config(range = 0.0..=90.0, default = 55.0, suffix = "°")]
    pub dangerous_yaw: f32,
    /// Runs away until the next click.
    #[config(default = true)]
    pub runaway_on_cooldown: bool,
    pub target_filter: TargetFilter,
    pub leader: Toggleable<Leader>,
}

/// How the target stands to the player.
struct Opponent<'a> {
    entity: &'a Entity,
    /// How far from it to go.
    range: f64,
    /// Whether it is too far away to hit the player.
    is_far: bool,
    /// Whether it looks somewhere else than at the player.
    looks_away: bool,
    /// Where the player is, seen from it.
    yaw_to_player: f32,
}

impl FightBot {
    /// The most important one of the enemies that the bot goes to.
    pub(super) fn find_target<'a>(
        &self,
        enemies: &[&'a Entity],
        scene: &Scene,
    ) -> Option<&'a Entity> {
        let TargetFilter {
            range,
            visible_only,
            not_when_void,
        } = self.target_filter;
        let player = &scene.player;
        enemies.iter().copied().find(|enemy| {
            let (own_eyes, eyes) = (player.eyes(), enemy.eyes());
            player.hitbox().distance_squared(eyes) <= range * range
                && (!visible_only || player.is_free(own_eyes, eyes, Shapes::Collider))
                && (!not_when_void || has_ground(enemy, scene))
        })
    }

    /// Presses the keys that bring the player to where the bot wants it to be. `will_click` is
    /// whether the player can attack in the next tick.
    pub(super) fn walk(&self, keys: &mut MovementKeys, will_click: bool, scene: &Scene) {
        let opponent = scene.target().map(|target| self.opponent(target, scene));
        let Some(goal) = self.goal(opponent.as_ref(), will_click, scene) else {
            return;
        };
        let player = &scene.player;
        let position = player.position();
        let way = goal - position;
        if way.x.hypot(way.z) > GOAL_RADIUS {
            let yaw = Rotation::looking_at(goal, position).yaw;
            keys.input = keys.input.towards(wrap_degrees(yaw - player.yaw()));
        }

        let does = |action| self.auto.contains(action);
        let runs_at_target = opponent.is_some_and(|it| it.is_far && !it.looks_away);
        if does(AutoMove::Swim) && player.is_in_water()
            || does(AutoMove::Jump) && player.collides_horizontally()
            || runs_at_target
            || self.leader.enabled && way.length() > self.leader.radius
        {
            keys.jump = true;
        }
    }

    fn opponent<'a>(&self, entity: &'a Entity, scene: &Scene) -> Opponent<'a> {
        let position = scene.player.position();
        let distance = position.distance(entity.position());
        let yaw_to_player = Rotation::looking_at(position, entity.eyes()).yaw;
        let turn = wrap_degrees(yaw_to_player - entity.yaw());
        Opponent {
            entity,
            range: scene.reach.range.min(distance),
            is_far: distance > self.opponent_range,
            looks_away: turn.abs() > self.dangerous_yaw,
            yaw_to_player,
        }
    }

    fn goal(&self, opponent: Option<&Opponent>, will_click: bool, scene: &Scene) -> Option<DVec3> {
        let position = scene.player.position();
        if self.leader.enabled
            && !self.leader.username.is_empty()
            && let Some(leader) = find_player(&self.leader.username)
        {
            return nearest(circle(leader, self.leader.radius, 45), position);
        }

        let opponent = opponent?;
        if self.runaway_on_cooldown && !opponent.is_far && !will_click {
            let away = Rotation::new(opponent.yaw_to_player, 0.0).direction_vector();
            return Some(position + away * opponent.range);
        }
        let (center, looks_to) = (opponent.entity.position(), opponent.entity.yaw());
        let hitbox = scene.player.hitbox();
        let spots = circle(center, opponent.range, 10).filter(|spot| {
            let yaw = Rotation::looking_at(*spot, center).yaw;
            let is_dangerous = wrap_degrees(looks_to - yaw).abs() <= self.dangerous_yaw;
            let hitbox = hitbox.translated(spot - position);
            !is_dangerous && !scene.player.collides_in(hitbox)
        });
        nearest(spots, position).or_else(|| {
            let view = Rotation::new(looks_to, 0.0).direction_vector();
            Some(center + view * opponent.range)
        })
    }
}

/// Points around `center`, every `step` degrees.
fn circle(center: DVec3, radius: f64, step: usize) -> impl Iterator<Item = DVec3> {
    (0..360_u16).step_by(step).map(move |yaw| {
        let direction = Rotation::new(f32::from(yaw), 0.0).direction_vector();
        center + direction * radius
    })
}

fn nearest(points: impl Iterator<Item = DVec3>, to: DVec3) -> Option<DVec3> {
    points.min_by(|a, b| {
        let distance = |point: &DVec3| point.distance_squared(to);
        distance(a).total_cmp(&distance(b))
    })
}

/// Where the player with this name is.
fn find_player(name: &str) -> Option<DVec3> {
    let players = Level::get()?.players();
    let player = players.iter().find(|player| player.name() == name)?;
    Some(player.position())
}

fn has_ground(entity: &Entity, scene: &Scene) -> bool {
    let mut below = entity.hitbox();
    if below.min.y < VOID {
        return false;
    }
    below.min.y = VOID;
    scene.player.collides_in(below)
}

#[handlers]
impl FightBot {
    #[on(priority = HIGHEST)]
    fn sprint(&mut self, event: &mut SprintEvent) {
        if self.auto.contains(AutoMove::Sprint)
            && event.player.input.is_moving()
            && matches!(
                event.source,
                SprintSource::Input | SprintSource::MovementTick
            )
        {
            event.sprint = true;
        }
    }

    #[on]
    fn jump_up_blocks(&mut self, event: &mut AutoJumpEvent) {
        if self.auto.contains(AutoMove::Jump) {
            event.allowed = true;
        }
    }
}
