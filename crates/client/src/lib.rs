//! The client, without the game: the [events](event) the game's hooks emit, the
//! [modules] that handle them, and the [`Client`] both sides share.
//!
//! Nothing here touches the JVM, so modules are tested by posting events. The `minecraft`
//! crate patches the game and emits these events from it.

pub mod event;
pub mod modules;
mod movement;

use std::sync::OnceLock;

use events::EventBus;
use module::{ModuleHandle, ModuleManager};

use modules::Sprint;
pub use movement::{DirectionalInput, PlayerState};

/// The event bus and the modules registered on it.
#[derive(Debug)]
pub struct Client {
    modules: ModuleManager,
    sprint: ModuleHandle<Sprint>,
}

impl Client {
    /// The client the game's hooks use, created on first use.
    pub fn get() -> &'static Client {
        static CLIENT: OnceLock<Client> = OnceLock::new();
        CLIENT.get_or_init(Client::new)
    }

    /// A client of its own, with every module of this crate.
    pub fn new() -> Self {
        let modules = ModuleManager::with_registered(EventBus::new());
        // Registering an existing module returns its handle.
        let sprint = modules.register(Sprint::default());
        Self { modules, sprint }
    }

    pub fn bus(&self) -> &EventBus {
        self.modules.bus()
    }

    pub fn modules(&self) -> &ModuleManager {
        &self.modules
    }

    /// The Sprint module's answer to `question` while it is running, `false` otherwise.
    pub fn sprint(&self, question: impl FnOnce(&Sprint) -> bool) -> bool {
        self.sprint.is_running() && self.sprint.read().is_some_and(|sprint| question(&sprint))
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}
