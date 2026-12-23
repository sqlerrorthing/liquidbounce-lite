//! Clicking like someone does; LiquidBounce's `utils.clicking`.

use std::collections::VecDeque;
use std::ops::RangeInclusive;

use configuration::Config;

use crate::math::gaussian;

/// When the clicks of a [`ClickPlan`] happen.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickTechnique {
    /// At irregular intervals, as a hand does.
    Human,
    /// At even intervals and as fast as allowed, for servers that only look at the time
    /// since the last attack.
    Constant,
}

/// How fast to click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClickRate {
    pub technique: ClickTechnique,
    /// Clicks per second.
    pub cps: RangeInclusive<u32>,
    pub max_per_tick: usize,
}

/// The length of a tick, like all times here in milliseconds.
const TICK: i64 = 50;
/// How far ahead the clicks are planned.
const HORIZON: i64 = 1000;
/// A series of clicks ends after so long without a click that was used.
const IDLE: i64 = 250;
/// How many clicks of the past to remember.
const HISTORY: usize = 32;

/// Clicks on a key, planned ahead: what waits for them can get ready.
///
/// The game counts the clicks that happen between two ticks and handles them in the second
/// one. So do the ticks of the plan, which are 50 ms apart even if those of the game are not
/// exactly that.
#[derive(Debug, Default)]
pub struct ClickPlan {
    rate: Option<ClickRate>,
    /// When the clicks happen, the first ones already have.
    times: VecDeque<i64>,
    /// The first one that is still to come.
    next: usize,
    tick_time: i64,
    /// When the series of clicks started.
    series_start: i64,
    /// The clicks per second in this series, 0 if not chosen yet.
    series_cps: f64,
    /// The clicks of the current tick, and how many of them are used up.
    due: usize,
    used: usize,
    idle_since: Option<i64>,
}

impl ClickPlan {
    /// Starts the next tick at the time `now`, with the clicks since the last one.
    pub fn tick(&mut self, now: i64, rate: &ClickRate) {
        if let Some(old) = self.rate.replace(rate.clone())
            && (&old.cps, old.max_per_tick) != (&rate.cps, rate.max_per_tick)
        {
            self.times.truncate(self.next.max(1));
            self.series_cps = 0.0;
        }

        if self.used > 0 {
            self.idle_since = None;
        } else if self.due > 0 {
            self.idle_since.get_or_insert(self.tick_time);
        }
        let is_idle = self.idle_since.is_some_and(|since| now - since > IDLE);
        if self.times.is_empty() || now - self.tick_time > IDLE || is_idle {
            *self = Self {
                rate: self.rate.take(),
                times: VecDeque::from([now]),
                tick_time: now - TICK,
                series_start: now,
                ..Self::default()
            };
        }

        let expected = self.tick_time + TICK;
        self.tick_time = if (now - expected).abs() > TICK {
            now
        } else {
            expected
        };
        self.plan_until(self.tick_time + HORIZON);
        let count = self.count_until(self.tick_time);
        self.next += count;
        self.due = count.min(rate.max_per_tick);
        self.used = 0;

        let forgotten = self.next.saturating_sub(HISTORY);
        self.times.drain(..forgotten);
        self.next -= forgotten;
    }

    /// How many clicks there are `ticks` from now; 0 is the current tick.
    pub fn clicks_in(&mut self, ticks: u32) -> usize {
        if ticks == 0 {
            return self.due;
        }
        let from = self.tick_time + i64::from(ticks - 1) * TICK;
        self.plan_until(from + TICK);
        let count = self.count_until(from + TICK) - self.count_until(from);
        count.min(self.rate.as_ref().map_or(0, |rate| rate.max_per_tick))
    }

    /// Uses up a click of the current tick, which has `clicks`. Returns whether there was one
    /// left.
    pub fn take(&mut self, clicks: usize) -> bool {
        let is_left = self.used < clicks;
        self.used += usize::from(is_left);
        is_left
    }

    /// The user clicked, which replaces the next click: the rate stays the same.
    pub fn clicked_by_user(&mut self) {
        self.times.remove(self.next);
    }

    /// The clicks to come until `time`.
    fn count_until(&self, time: i64) -> usize {
        let to_come = self.times.iter().skip(self.next);
        to_come.take_while(|click| **click <= time).count()
    }

    fn plan_until(&mut self, time: i64) {
        let Some(rate) = self.rate.clone() else {
            return;
        };
        while let Some(last) = self.times.back().copied().filter(|last| *last <= time) {
            let next = last + self.interval(last - self.series_start, &rate);
            let earliest = self
                .times
                .len()
                .checked_sub(rate.max_per_tick)
                .map_or(next, |index| self.times[index] + TICK);
            self.times.push_back(next.max(earliest));
        }
    }

    /// The time until the next click, `age` after the start of the series.
    #[allow(clippy::cast_possible_truncation)]
    fn interval(&mut self, age: i64, rate: &ClickRate) -> i64 {
        const SIGMA: f64 = 0.45;

        let (min, max) = (f64::from(*rate.cps.start()), f64::from(*rate.cps.end()));
        match rate.technique {
            ClickTechnique::Human => {
                if age == 0 || self.series_cps == 0.0 {
                    self.series_cps = min + fastrand::f64() * (max - min);
                }
                // Moved so that the mean of the intervals fits, and not the median.
                let mu = (1000.0 / self.series_cps).ln() - SIGMA * SIGMA / 2.0;
                let interval = (mu + SIGMA * gaussian()).exp();
                (interval.round() as i64).clamp(10, 1000)
            }
            ClickTechnique::Constant => (1000.0 / max).round() as i64,
        }
    }
}
