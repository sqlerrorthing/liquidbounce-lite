use std::ops::RangeInclusive;

use configuration::{Config, Modes};
use events::Ctx;
use module::{Module, ModuleCtx, handlers, module};

use crate::combat::CombatManager;
use crate::event::{GameTickEvent, PlayerTeleportEvent, PlayerUpdateEvent};
use crate::request::RequestPriority;
use crate::timer;

/// Always the same speed.
#[derive(Config, Debug, Clone)]
pub struct Classic {
    #[config(range = 0.1..=20.0, default = 2.0)]
    pub speed: f32,
}

/// Two speeds in turns.
#[derive(Config, Debug, Clone)]
pub struct Pulse {
    #[config(range = 0.1..=20.0, default = 0.5)]
    pub normal_speed: f32,
    #[config(range = 1..=500, default = 20, suffix = "ticks")]
    pub normal_speed_ticks: u32,
    #[config(range = 0.1..=20.0, default = 2.0)]
    pub boost_speed: f32,
    #[config(range = 1..=500, default = 20, suffix = "ticks")]
    pub boost_speed_ticks: u32,
    /// Starts the next speed only while you move.
    pub on_move: bool,
}

/// Fast while you move, with the time saved up while you stand.
#[derive(Config, Debug, Clone)]
pub struct Boost {
    #[config(range = 0.1..=20.0, default = 1.3)]
    pub boost_speed: f32,
    #[config(range = 0.1..=20.0, default = 0.6)]
    pub slow_speed: f32,
    /// Runs at the normal speed in a fight.
    #[config(default = true)]
    pub normalize_during_combat: bool,
    /// How far the game may be behind the server. Being fast stops at the start, which is
    /// below 0 for anticheats that let you run ahead, and being slow at the end.
    #[config(range = -100..=200, default = 0..=20, suffix = "ticks")]
    pub balance: RangeInclusive<i32>,
    /// Starts over when the server puts you back.
    #[config(default = true)]
    pub reset_balance_on_flag: bool,
}

#[derive(Config, Debug, Clone)]
pub enum TimerMode {
    Classic(Classic),
    Pulse(Pulse),
    Boost(Boost),
}

/// Where [`Pulse`] is.
#[derive(Debug, Clone, Copy, Default)]
struct PulseState {
    /// Whether the boost is next.
    boost: bool,
    /// The ticks left until then.
    ticks: u32,
}

/// Changes the speed the game is running at.
#[module(category = World, disable_on_quit, tag = "mode")]
#[derive(Debug)]
pub struct Timer {
    pub mode: Modes<TimerMode>,
    #[config(skip)]
    pulse: PulseState,
}

impl Module for Timer {
    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.pulse = PulseState::default();
    }
}

#[handlers]
impl Timer {
    /// The speeds go on while the game is paused, like the timer's requests.
    #[on(GameTickEvent)]
    fn count_pulse(&mut self) {
        self.pulse = match self.mode.get() {
            TimerMode::Pulse(_) => PulseState {
                ticks: self.pulse.ticks.saturating_sub(1),
                ..self.pulse
            },
            _ => PulseState::default(),
        };
    }

    #[on]
    fn change_speed(&mut self, event: &PlayerUpdateEvent, cx: &mut Ctx<'_, Self>) {
        let Some(module) = cx.current_module() else {
            return;
        };
        let timer = cx.bus().shared::<timer::Timer>();
        let priority = RequestPriority::IMPORTANT_FOR_USAGE_1;
        let moving = event.player.moving;
        match self.mode.get() {
            TimerMode::Classic(mode) => timer.request(&module, mode.speed, priority, 1),
            TimerMode::Pulse(mode) => {
                if self.pulse.ticks > 0 || mode.on_move && !moving {
                    return;
                }
                let (speed, ticks) = if self.pulse.boost {
                    (mode.boost_speed, mode.boost_speed_ticks)
                } else {
                    (mode.normal_speed, mode.normal_speed_ticks)
                };
                self.pulse = PulseState {
                    boost: !self.pulse.boost,
                    ticks,
                };
                timer.request(&module, speed, priority, ticks);
            }
            TimerMode::Boost(mode) => {
                let combat = cx.bus().shared::<CombatManager>();
                if mode.normalize_during_combat && combat.is_in_combat() {
                    timer.request(&module, 1.0, priority, 1);
                } else if moving {
                    timer.request_balanced(&module, mode.boost_speed, priority, &mode.balance);
                } else if !event.inventory_or_chest_open {
                    timer.request_balanced(&module, mode.slow_speed, priority, &mode.balance);
                }
            }
        }
    }

    #[on(PlayerTeleportEvent)]
    fn put_back(&mut self, cx: &mut Ctx<'_, Self>) {
        if let TimerMode::Boost(mode) = self.mode.get()
            && mode.reset_balance_on_flag
        {
            cx.bus().shared::<timer::Timer>().reset_balance();
        }
    }
}
