//! What the server gives away about itself; LiquidBounce's `ServerObserver`.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;

/// How many of the last intervals between time packets to take the average of.
const INTERVALS: usize = 15;
/// How many ticks the server lets pass between two of them, and the most it ticks in a second.
const TICKS: f64 = 20.0;

#[derive(Debug, Default)]
struct State {
    last_time: Option<Instant>,
    /// In seconds.
    intervals: VecDeque<f64>,
    /// How many ticks per second the server has told the game to run at.
    tick_rate: f64,
}

/// Knows how well the server keeps up.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::server), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct ServerObserver(Arc<Mutex<State>>);

impl ServerObserver {
    /// How many ticks the server runs per second, measured at the packets that tell the time.
    /// `None` before there were enough of them.
    #[allow(clippy::cast_precision_loss)]
    pub fn ticks_per_second(&self) -> Option<f64> {
        let state = self.0.lock();
        let average = state.intervals.iter().sum::<f64>() / state.intervals.len() as f64;
        (average > 0.0).then(|| (TICKS / average).min(TICKS))
    }

    /// How fast the server ticks compared to the game, 1 as long as that is unknown.
    pub fn tick_speed(&self) -> f64 {
        let ticks_per_second = self.ticks_per_second();
        let tick_rate = self.0.lock().tick_rate;
        ticks_per_second.map_or(1.0, |ticks| ticks / tick_rate)
    }

    /// Called by the game when the server tells the time, which it does every 20 ticks.
    /// `tick_rate` is how many of them the game runs per second.
    pub fn time_updated(&self, now: Instant, tick_rate: f64) {
        let mut state = self.0.lock();
        state.tick_rate = tick_rate;
        if let Some(last) = state.last_time.replace(now) {
            state.intervals.push_back((now - last).as_secs_f64());
            if state.intervals.len() > INTERVALS {
                state.intervals.pop_front();
            }
        }
    }

    pub(crate) fn disconnected(&self) {
        *self.0.lock() = State::default();
    }
}
