use std::time::{SystemTime, UNIX_EPOCH};

fn current_time_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as _
}

#[derive(Default, Debug, Copy, Clone)]
pub struct Chronometer {
    last_update: u64
}

impl Chronometer {
    pub fn elapsed(&self) -> u64 {
        current_time_millis() - self.last_update
    }

    pub fn elapsed_until(&self, time: u64) -> u64 {
        time - self.last_update
    }

    pub fn has_elapsed(&self, ms: u64) -> bool {
        self.last_update + ms < current_time_millis()
    }

    pub fn has_at_least_elapsed(&self, ms: u64) -> bool {
        self.last_update + ms <= current_time_millis()
    }

    pub fn reset(&mut self) {
        self.last_update = current_time_millis()
    }
}
