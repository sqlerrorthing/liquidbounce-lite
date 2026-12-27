//! How the whole GUI and the elements of the HUD show and hide: they pop in and out.
//!
//! For the whole GUI the game draws this, not GPUI. It has the last picture, so the GUI can
//! still pop out when it is closed and the player is in control again.

use std::time::{Duration, Instant};

/// The color of the game's dimming behind the GUI, with the alpha in the highest byte.
pub const BACKDROP: u32 = 0x5900_0000;

const IN: Duration = Duration::from_millis(260);
const OUT: Duration = Duration::from_millis(180);
/// The size it comes from and goes to.
const SMALL: f32 = 0.86;

/// How the picture is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Around the middle.
    pub scale: f32,
    pub opacity: f32,
}

impl Pose {
    const HIDDEN: Self = Self {
        scale: SMALL,
        opacity: 0.0,
    };
    pub(crate) const SHOWN: Self = Self {
        scale: 1.0,
        opacity: 1.0,
    };
}

/// The animation, hidden at first.
#[derive(Debug, Clone, Copy)]
pub struct Pop {
    is_open: bool,
    since: Instant,
    from: Pose,
    to: Pose,
}

impl Default for Pop {
    fn default() -> Self {
        Self {
            is_open: false,
            since: Instant::now(),
            from: Pose::HIDDEN,
            to: Pose::HIDDEN,
        }
    }
}

impl Pop {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.is_open
    }

    /// Shows or hides it, from how it looks at `now`.
    pub fn set_open(&mut self, is_open: bool, now: Instant) {
        let to = if is_open { Pose::SHOWN } else { Pose::HIDDEN };
        self.go(is_open, to, now);
    }

    /// Hides it too, but it keeps its size: for what lies on something that stays.
    pub fn fade_out(&mut self, now: Instant) {
        let scale = self.pose(now).unwrap_or(Pose::SHOWN).scale;
        let to = Pose {
            scale,
            ..Pose::HIDDEN
        };
        self.go(false, to, now);
    }

    fn go(&mut self, is_open: bool, to: Pose, now: Instant) {
        if self.is_open != is_open {
            *self = Self {
                is_open,
                since: now,
                from: self.pose(now).unwrap_or(Pose::HIDDEN),
                to,
            };
        }
    }

    /// `None` when nothing shows.
    #[must_use]
    pub fn pose(&self, now: Instant) -> Option<Pose> {
        if !self.is_open && self.from == Pose::HIDDEN {
            return None;
        }
        let time = now.saturating_duration_since(self.since).as_secs_f32();
        let to = self.to;
        let length = if self.is_open { IN } else { OUT };
        let time = time / length.as_secs_f32();
        if time >= 1.0 {
            return self.is_open.then_some(to);
        }
        let (scale, opacity) = if self.is_open {
            // It can be seen early, so that it feels immediate.
            (overshoot(time), 1.0 - (1.0 - (time * 2.0).min(1.0)).powi(2))
        } else {
            (1.0 - overshoot(1.0 - time), time * time)
        };
        let Pose {
            scale: s,
            opacity: o,
        } = self.from;
        Some(Pose {
            scale: s + (to.scale - s) * scale,
            opacity: o + (to.opacity - o) * opacity,
        })
    }
}

/// Goes from 0 to 1, but first a bit further.
fn overshoot(time: f32) -> f32 {
    const BY: f32 = 2.2;
    let left = time - 1.0;
    1.0 + (BY + 1.0) * left.powi(3) + BY * left.powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    #[test]
    fn it_pops_in_and_out() {
        let start = Instant::now();
        let mut pop = Pop::default();
        assert_eq!(pop.pose(start), None);

        pop.set_open(true, start);
        let first = pop.pose(start).unwrap();
        assert!(first.opacity < 0.01 && first.scale < 0.87);
        let largest = (0..260)
            .map(|time| pop.pose(at(start, time)).unwrap().scale)
            .fold(0.0, f32::max);
        assert!((1.01..1.05).contains(&largest), "{largest}");
        assert_eq!(pop.pose(at(start, 260)), Some(Pose::SHOWN));

        let start = at(start, 1000);
        pop.set_open(false, start);
        assert!(pop.pose(at(start, 40)).unwrap().scale > 1.0);
        let late = pop.pose(at(start, 170)).unwrap();
        assert!(late.scale < 0.9 && late.opacity < 0.2, "{late:?}");
        assert_eq!(pop.pose(at(start, 180)), None);
    }

    #[test]
    fn it_fades_out_in_its_size() {
        let start = Instant::now();
        let mut pop = Pop::default();
        pop.set_open(true, start);
        let start = at(start, 1000);
        pop.fade_out(start);
        let pose = pop.pose(at(start, 120)).unwrap();
        assert!(pose.scale == 1.0 && pose.opacity < 0.7, "{pose:?}");
        assert_eq!(pop.pose(at(start, 180)), None);
    }

    #[test]
    fn it_turns_around_without_a_jump() {
        let start = Instant::now();
        let mut pop = Pop::default();
        pop.set_open(true, start);
        let turn = at(start, 60);
        let before = pop.pose(turn).unwrap();
        pop.set_open(false, turn);
        let after = pop.pose(turn).unwrap();
        assert!((before.scale - after.scale).abs() < 0.001);
        assert!((before.opacity - after.opacity).abs() < 0.001);
    }
}
