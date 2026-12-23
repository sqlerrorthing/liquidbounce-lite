use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use configuration::Config;
use parking_lot::Mutex;

/// How long one shows.
const DURATION: Duration = Duration::from_secs(3);

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Info,
    Success,
    Error,
    /// A module was enabled.
    Enabled,
    /// A module was disabled.
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Stays when a notification takes the place of an older one.
    pub id: u64,
    pub title: String,
    pub message: String,
    pub severity: Severity,
    until: Instant,
}

/// What the client tells the user in the HUD; LiquidBounce's `notification`.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::notifications), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct Notifications {
    list: Arc<Mutex<Vec<Notification>>>,
    ids: Arc<AtomicU64>,
}

impl Notifications {
    pub fn push(&self, title: impl Into<String>, message: impl Into<String>, severity: Severity) {
        self.push_at(title.into(), message.into(), severity, Instant::now());
    }

    fn push_at(&self, title: String, message: String, severity: Severity, now: Instant) {
        let is_toggle =
            |severity: Severity| matches!(severity, Severity::Enabled | Severity::Disabled);
        let mut list = self.list.lock();
        // A module that is toggled again changes its notification.
        let same = list.iter().position(|other| {
            is_toggle(severity) && is_toggle(other.severity) && other.message == message
        });
        let id = match same {
            Some(index) => list.remove(index).id,
            None => self.ids.fetch_add(1, Ordering::Relaxed),
        };
        let notification = Notification {
            id,
            title,
            message,
            severity,
            until: now + DURATION,
        };
        list.insert(0, notification);
    }

    /// Those that show now, the newest first.
    pub fn current(&self) -> Vec<Notification> {
        self.at(Instant::now())
    }

    fn at(&self, now: Instant) -> Vec<Notification> {
        let mut list = self.list.lock();
        list.retain(|notification| notification.until > now);
        list.clone()
    }
}

impl Notification {
    /// One that is not in the list, to show how they look.
    pub fn sample(title: &str, message: &str, severity: Severity) -> Self {
        static NOW: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        Self {
            id: u64::MAX,
            title: title.to_owned(),
            message: message.to_owned(),
            severity,
            until: *NOW.get_or_init(Instant::now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toggle_replaces_the_last_one_of_the_module() {
        let notifications = Notifications::default();
        let start = Instant::now();
        let push = |message: &str, severity, after| {
            notifications.push_at(String::new(), message.into(), severity, start + after);
        };
        push("Fly", Severity::Enabled, Duration::ZERO);
        push("Sprint", Severity::Enabled, Duration::from_secs(1));
        push("Fly", Severity::Disabled, Duration::from_secs(2));
        let shown = notifications.at(start + Duration::from_millis(3500));
        let shown: Vec<_> = shown.iter().map(|it| (it.id, it.severity)).collect();
        assert_eq!(shown, [(0, Severity::Disabled), (1, Severity::Enabled)]);
        assert_eq!(notifications.at(start + Duration::from_secs(4)).len(), 1);
        assert!(notifications.at(start + Duration::from_secs(5)).is_empty());
    }
}
