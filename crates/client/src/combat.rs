//! What modules have to agree on about fighting; LiquidBounce's `CombatManager`.

mod criticals;

use std::sync::Arc;

use parking_lot::Mutex;

use crate::server::ServerObserver;
use crate::timer::Timer;
use crate::world::LocalPlayer;

pub use criticals::CriticalHits;

/// How long a fight goes on after an attack.
const COMBAT_TICKS: u32 = 40;

#[derive(Debug, Default)]
struct State {
    /// The ticks left without attacks.
    pause: u32,
    /// The ticks left of a fight.
    combat: u32,
    has_target: bool,
    /// [`Timer::real_ticks`] when the server started the cooldown of attacks again.
    cooldown_start: f64,
}

/// Knows when the player fights, and stops attacks for a while, for modules that need the
/// player's hands.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::combat), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct CombatManager(Arc<Mutex<State>>);

impl CombatManager {
    /// Stops attacks until `ticks` more ticks have started, or longer if someone else
    /// wants that.
    pub fn pause_for_at_least(&self, ticks: u32) {
        let mut state = self.0.lock();
        state.pause = state.pause.max(ticks);
    }

    pub fn is_paused(&self) -> bool {
        self.0.lock().pause > 0
    }

    /// Called by the game when the player attacks a
    /// [target](crate::modules::client::Targets::combat).
    pub fn attacked(&self) {
        self.0.lock().combat = COMBAT_TICKS;
    }

    /// Whether the player fights.
    pub fn is_in_combat(&self) -> bool {
        let state = self.0.lock();
        state.combat > 0 || state.has_target
    }

    /// Tells whether [`KillAura`](crate::modules::combat::KillAura) has a target, which is a
    /// fight already before the first hit.
    pub(crate) fn set_has_target(&self, has_target: bool) {
        self.0.lock().has_target = has_target;
    }

    pub(crate) fn tick(&self) {
        let mut state = self.0.lock();
        state.pause = state.pause.saturating_sub(1);
        state.combat = state.combat.saturating_sub(1);
    }

    pub(crate) fn change_world(&self, timer: &Timer) {
        *self.0.lock() = State {
            cooldown_start: timer.real_ticks(),
            ..State::default()
        };
    }
}

/// The cooldown of attacks, as the server counts it. The game counts its own ticks, of which
/// a [`Timer`] may run more or less.
impl CombatManager {
    /// Called by the game when the server starts the cooldown again: after every swing,
    /// attack and change of the item in the hand.
    pub fn restart_cooldown(&self, timer: &Timer) {
        self.0.lock().cooldown_start = timer.real_ticks();
    }

    /// How many ticks the cooldown has been running for, `ahead` ticks from now.
    pub fn cooldown_ticks(&self, timer: &Timer, server: &ServerObserver, ahead: i32) -> f32 {
        let ticks = timer.real_ticks() - self.0.lock().cooldown_start + f64::from(ahead);
        // The server counts whole ticks. And a speed that is measured a little too low should
        // not hold a hit back.
        (ticks * server.tick_speed()).round() as f32
    }

    /// Which part of the cooldown is over, `ahead` ticks from now. It goes on after 1.
    pub fn cooldown_progress(
        &self,
        timer: &Timer,
        server: &ServerObserver,
        player: &LocalPlayer,
        ahead: i32,
    ) -> f32 {
        (self.cooldown_ticks(timer, server, ahead) + 0.5) / player.attack_delay()
    }

    /// Whether a hit now is a critical one, if the player does not sprint.
    pub fn is_critical(
        &self,
        timer: &Timer,
        server: &ServerObserver,
        player: &LocalPlayer,
    ) -> bool {
        !player.is_on_ground()
            && player.fall_distance() > 0.0
            && player.can_crit()
            && self.cooldown_progress(timer, server, player, 0) > 0.9
    }
}
