use configuration::Config;

use super::CombatManager;
use crate::DVec3;
use crate::server::ServerObserver;
use crate::timer::Timer;
use crate::world::{LocalPlayer, World};

/// The speed the player jumps with, in blocks per tick.
const JUMP_SPEED: f64 = 0.42;
/// How much faster the player falls with every tick.
const GRAVITY: f64 = 0.08;

/// When to attack, seen from the critical hits; LiquidBounce's `CriticalsSelectionMode`.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CriticalHits {
    /// Waits for a critical hit if there is going to be one soon.
    Smart,
    /// Does not care.
    Ignore,
    /// Only attacks with critical hits.
    Always,
}

impl CriticalHits {
    /// Whether an attack now is what the user wants.
    pub fn allows_attack(
        self,
        combat: &CombatManager,
        timer: &Timer,
        server: &ServerObserver,
        player: &LocalPlayer,
        world: &impl World,
    ) -> bool {
        let progress = combat.cooldown_progress(timer, server, player, 0);
        match self {
            Self::Ignore => true,
            Self::Always => {
                player.can_crit
                    && !player.on_ground
                    && !player.sprinting
                    && progress > 0.9
                    && player.fall_distance > 0.0
            }
            Self::Smart => {
                // In ticks of the game, which are more than those of a server that lags.
                let waited = combat.cooldown_ticks(timer, server, 0);
                let left = f64::from(player.attack_delay * 0.9 - 0.5 - waited);
                let ready_in = (left / server.tick_speed()).max(0.0);
                !should_wait(player, world, progress, ready_in)
            }
        }
    }
}

/// Whether the next hit is a critical one if the player waits for it. `ready_in` is when the
/// cooldown allows that, in ticks.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn should_wait(player: &LocalPlayer, world: &impl World, progress: f32, ready_in: f64) -> bool {
    if player.gliding || !player.can_crit || player.on_ground && !player.jumping {
        return false;
    }
    let speed = player.velocity.y;
    if !player.on_ground && speed <= 0.0 {
        if player.fall_distance > 0.0 && progress > 0.9 {
            return false;
        }
        let landing = world.landing(DVec3::ZERO, (ready_in + 1.0) as u32);
        return landing.is_none_or(|tick| tick >= ready_in as u32);
    }

    let (motion, speed) = if player.on_ground {
        (DVec3::Y * JUMP_SPEED, JUMP_SPEED)
    } else {
        (DVec3::ZERO, speed)
    };
    // The player has to fall for it.
    let falls_in = speed / GRAVITY;
    let landing = world.landing(motion, (ready_in.max(falls_in) + 5.0) as u32);
    landing.is_none_or(|tick| tick >= falls_in as u32)
}
