//! Modules asking for the same thing at the same time; LiquidBounce's `RequestHandler`.

use std::fmt;
use std::sync::{Arc, Weak};

use module::DynModule;

/// Which request wins: **the higher one**. LiquidBounce's `Priority`; the constants are
/// the usual levels, any number between them works too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct RequestPriority(pub i32);

impl RequestPriority {
    pub const NOT_IMPORTANT: Self = Self(-20);
    pub const NORMAL: Self = Self(0);
    pub const IMPORTANT_FOR_USAGE_1: Self = Self(20);
    /// KillAura and the like.
    pub const IMPORTANT_FOR_USAGE_2: Self = Self(30);
    pub const IMPORTANT_FOR_USAGE_3: Self = Self(35);
    /// Scaffold and the like.
    pub const IMPORTANT_FOR_PLAYER_LIFE: Self = Self(40);
    pub const IMPORTANT_FOR_USER_SAFETY: Self = Self(60);
}

struct Request<T> {
    provider: Weak<dyn DynModule>,
    priority: RequestPriority,
    expires_at: u64,
    value: T,
}

impl<T> Request<T> {
    /// Without locking the module, so this is safe while handlers run.
    fn is_enabled(&self) -> bool {
        self.provider
            .upgrade()
            .is_some_and(|module| module.is_enabled() || module.info().not_activatable)
    }
}

/// The requests of all modules for one thing, of which the most important is
/// [active](Self::active).
///
/// A module has one request: a new one replaces it. A request ends when its ticks are
/// over or its module is disabled. Of equally important requests the one of the module
/// that asked first stays active until it ends, so two modules do not take turns.
pub struct RequestHandler<T> {
    tick: u64,
    /// Most important first.
    requests: Vec<Request<T>>,
}

impl<T> RequestHandler<T> {
    pub const fn new() -> Self {
        Self {
            tick: 0,
            requests: Vec::new(),
        }
    }

    /// Requests `value` for `module`, for `ticks` calls of [`tick`](Self::tick).
    pub fn request(
        &mut self,
        module: &Arc<dyn DynModule>,
        priority: RequestPriority,
        ticks: u32,
        value: T,
    ) {
        let request = Request {
            provider: Arc::downgrade(module),
            priority,
            expires_at: self.tick + u64::from(ticks),
            value,
        };
        let previous = self
            .requests
            .iter()
            .position(|r| r.provider.ptr_eq(&request.provider));
        match previous {
            Some(at) if self.requests[at].priority == priority => self.requests[at] = request,
            previous => {
                if let Some(at) = previous {
                    self.requests.remove(at);
                }
                let at = self.requests.partition_point(|r| r.priority >= priority);
                self.requests.insert(at, request);
            }
        }
    }

    /// The most important request that has not ended.
    pub fn active(&self) -> Option<&T> {
        self.requests
            .iter()
            .find(|r| r.expires_at > self.tick && r.is_enabled())
            .map(|r| &r.value)
    }

    /// Lets a tick pass and drops the requests that ended.
    pub fn tick(&mut self) {
        self.tick += 1;
        let tick = self.tick;
        self.requests
            .retain(|r| r.expires_at > tick && r.is_enabled());
    }

    /// The modules with a request.
    pub(crate) fn providers(&self) -> Vec<Arc<dyn DynModule>> {
        let providers = self.requests.iter();
        providers.filter_map(|r| r.provider.upgrade()).collect()
    }

    /// Drops the request of a module.
    pub fn cancel(&mut self, module: &Arc<dyn DynModule>) {
        let provider = Arc::downgrade(module);
        self.requests.retain(|r| !r.provider.ptr_eq(&provider));
    }

    pub fn clear(&mut self) {
        self.requests.clear();
    }
}

impl<T> Default for RequestHandler<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for RequestHandler<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let requests = self.requests.iter().map(|r| {
            let name = r.provider.upgrade().map(|module| module.name());
            (name, r.priority, &r.value)
        });
        f.debug_list().entries(requests).finish()
    }
}
