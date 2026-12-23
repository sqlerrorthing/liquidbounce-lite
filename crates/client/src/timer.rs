//! The speed of the game; LiquidBounce's `Timer`.

use std::ops::RangeInclusive;
use std::sync::Arc;

use module::DynModule;
use parking_lot::Mutex;

use crate::request::{RequestHandler, RequestPriority};

/// How many ticks back [`Timer::held_ticks_within`] can look.
const HELD_HISTORY: usize = 20;

#[derive(Debug)]
struct State {
    speeds: RequestHandler<f32>,
    /// Their ticks are the ticks held back, not those of the game.
    holds: RequestHandler<()>,
    balance: f32,
    real_ticks: f64,
    /// The speed the ticks of the current frame run at.
    frame_speed: f32,
    /// Where the tick loop of the current frame ends.
    frame_end: i32,
    /// Extra ticks that still have to run.
    burst_ticks: u32,
    bursting: bool,
    /// Ticks held back since the last one that ran.
    held_ticks: u32,
    /// Ticks held back before each of the last ticks that ran, as a ring.
    held_history: [u32; HELD_HISTORY],
    /// Where the next tick goes in `held_history`.
    held_history_end: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            speeds: RequestHandler::new(),
            holds: RequestHandler::new(),
            balance: 0.0,
            real_ticks: 0.0,
            frame_speed: 1.0,
            frame_end: 0,
            burst_ticks: 0,
            bursting: false,
            held_ticks: 0,
            held_history: [0; HELD_HISTORY],
            held_history_end: 0,
        }
    }
}

impl State {
    fn balance_within(&mut self, range: &RangeInclusive<i32>) -> f32 {
        let (start, end) = (*range.start() as f32, *range.end() as f32);
        self.balance = self.balance.max(start).min(end);
        self.balance
    }

    fn spendable_ticks(&mut self, range: &RangeInclusive<i32>) -> u32 {
        // Not negative, as the balance is in the range.
        (self.balance_within(range) - *range.start() as f32) as u32
    }

    /// Drops the ticks left in the frame that a hold covers: their time passes without them.
    fn hold_ticks(&mut self, index: i32) {
        let mut held = 0;
        while index < self.frame_end && self.holds.active().is_some() {
            self.holds.tick();
            self.frame_end -= 1;
            held += 1;
        }
        self.balance += held as f32 / self.frame_speed;
        self.held_ticks += held;
    }
}

/// How fast the game ticks for the player.
///
/// It also keeps the balance: how many ticks the game is behind the time that the server
/// saw pass. A speed below 1 and [held](Self::hold) ticks save it up, a speed above 1 and
/// [burst](Self::burst) ticks spend it, whatever module caused them. Anticheats only notice
/// a game that has run ahead, so a module that is fast after it was slow stays within that.
///
/// A handle: clones are the same timer. Every [`Client`](crate::Client) has
/// [one](crate::Client::timer), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct Timer(Arc<Mutex<State>>);

/// What modules ask for.
impl Timer {
    /// Asks for a speed for `module`, 1 being the normal one, for the rest of this tick
    /// and `ticks` more. The most important request counts.
    pub fn request(
        &self,
        module: &Arc<dyn DynModule>,
        speed: f32,
        priority: RequestPriority,
        ticks: u32,
    ) {
        let mut state = self.0.lock();
        state.speeds.request(module, priority, ticks + 1, speed);
    }

    /// [Requests](Self::request) a speed for a tick, if the balance allows it: a fast one
    /// while it is above the start of `range`, a slow one while it is below the end.
    /// Returns whether it does.
    pub fn request_balanced(
        &self,
        module: &Arc<dyn DynModule>,
        speed: f32,
        priority: RequestPriority,
        range: &RangeInclusive<i32>,
    ) -> bool {
        let balance = self.balance_within(range);
        let allowed = if speed > 1.0 {
            balance > *range.start() as f32
        } else if speed < 1.0 {
            balance < *range.end() as f32
        } else {
            true
        };
        if allowed {
            self.request(module, speed, priority, 1);
        }
        allowed
    }

    /// Holds back the next `ticks` ticks of the game, while `module` runs; 0 ends that.
    /// Nothing ticks meanwhile, and the server sees lag.
    pub fn hold(&self, module: &Arc<dyn DynModule>, ticks: u32) {
        let mut state = self.0.lock();
        state
            .holds
            .request(module, RequestPriority::NORMAL, ticks, ());
    }

    /// Runs up to `ticks` more ticks right after the current one, all at once, as many as
    /// the balance has above the start of `range`. Returns how many. Only in a world.
    pub fn burst(&self, ticks: u32, range: &RangeInclusive<i32>) -> u32 {
        let mut state = self.0.lock();
        let spendable = state.spendable_ticks(range);
        let count = ticks.min(spendable.saturating_sub(state.burst_ticks));
        state.burst_ticks += count;
        count
    }

    pub fn speed(&self) -> f32 {
        self.0.lock().speeds.active().copied().unwrap_or(1.0)
    }

    /// How many ticks the game is behind the server, negative if it has run ahead.
    pub fn balance(&self) -> f32 {
        self.0.lock().balance
    }

    /// The balance, after limiting it to `range` for good: more than the end is not worth
    /// saving, and the start is how far a module wants to run ahead.
    pub fn balance_within(&self, range: &RangeInclusive<i32>) -> f32 {
        self.0.lock().balance_within(range)
    }

    /// How many more ticks the balance pays for.
    pub fn spendable_ticks(&self, range: &RangeInclusive<i32>) -> u32 {
        self.0.lock().spendable_ticks(range)
    }

    /// Forgets the balance, once the server has put the player back.
    pub fn reset_balance(&self) {
        self.0.lock().balance = 0.0;
    }

    /// The time that has passed, in ticks of the normal speed, whatever ran in it. Only the
    /// difference of two readings means something.
    pub fn real_ticks(&self) -> f64 {
        self.0.lock().real_ticks
    }

    /// Whether the current tick is one of a [burst](Self::burst).
    pub fn is_bursting(&self) -> bool {
        self.0.lock().bursting
    }

    /// Whether the last tick was [held back](Self::hold).
    pub fn is_held(&self) -> bool {
        self.0.lock().held_ticks > 0
    }

    /// How many ticks were held back in the last `ticks` ticks, at most 20. What counts
    /// down each tick, like the time an entity is hurt, is that far behind the server.
    pub fn held_ticks_within(&self, ticks: usize) -> u32 {
        let state = self.0.lock();
        let newest_first = (1..=HELD_HISTORY)
            .map(|back| (state.held_history_end + HELD_HISTORY - back) % HELD_HISTORY);
        let history = newest_first.take(ticks).map(|at| state.held_history[at]);
        state.held_ticks + history.sum::<u32>()
    }
}

/// What the game tells.
impl Timer {
    /// Called when a frame starts, with the ticks since the last one. Returns how many the
    /// game advances by.
    pub fn scale_frame(&self, ticks: f32) -> f32 {
        let speed = self.speed();
        let speed = if speed > 0.0 { speed } else { 1.0 };
        self.0.lock().frame_speed = speed;
        ticks * speed
    }

    /// Called before each tick of a frame that advances by `ticks`, with the index of the
    /// tick. Returns where the frame's ticks end: earlier for those that are held back,
    /// later for those of a burst, which run once nothing is held any more.
    pub fn frame_ticks(&self, ticks: i32, index: i32) -> i32 {
        let state = &mut *self.0.lock();
        if index == 0 {
            state.frame_end = ticks;
            state.real_ticks += f64::from(ticks) / f64::from(state.frame_speed);
        }
        state.hold_ticks(index);
        state.bursting = state.burst_ticks > 0 && state.holds.active().is_none();
        if state.bursting {
            state.burst_ticks -= 1;
            state.frame_end += 1;
        }
        if index < state.frame_end {
            state.held_history[state.held_history_end] = state.held_ticks;
            state.held_history_end = (state.held_history_end + 1) % HELD_HISTORY;
            state.held_ticks = 0;
        }
        state.frame_end
    }

    /// Called when the player ticks.
    pub fn player_ticked(&self) {
        let mut state = self.0.lock();
        // It took 1 / speed ticks of time, or none in a burst.
        if !state.bursting {
            state.balance += 1.0 / state.frame_speed;
        }
        state.balance -= 1.0;
    }

    pub(crate) fn tick(&self) {
        self.0.lock().speeds.tick();
    }

    /// Requested speeds stay: they end by themselves.
    pub(crate) fn change_world(&self) {
        let mut state = self.0.lock();
        state.balance = 0.0;
        state.burst_ticks = 0;
        state.held_ticks = 0;
        state.held_history = [0; HELD_HISTORY];
        state.holds.clear();
    }
}
