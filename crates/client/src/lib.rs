//! The client, without the game: the [events](event) the game's hooks emit, the
//! [modules] that handle them, and the [`Client`] both sides share.
//!
//! Nothing here touches the JVM, so modules are tested by posting events. The `minecraft`
//! crate patches the game and emits these events from it.

pub mod event;
mod math;
pub mod modules;
mod movement;
pub mod request;
pub mod rotation;

use std::sync::OnceLock;

use events::EventBus;
use module::ModuleManager;

pub use glam::DVec3;
pub use math::Rotation;
pub use movement::{DirectionalInput, MovementKeys, PlayerState, PlayerView};
use rotation::RotationManager;

/// The event bus and the modules registered on it.
#[derive(Debug)]
pub struct Client {
    modules: ModuleManager,
}

impl Client {
    /// The client the game's hooks use, created on first use.
    pub fn get() -> &'static Client {
        static CLIENT: OnceLock<Client> = OnceLock::new();
        CLIENT.get_or_init(Client::new)
    }

    /// A client of its own, with every module of this crate.
    pub fn new() -> Self {
        Self {
            modules: ModuleManager::with_registered(EventBus::new()),
        }
    }

    pub fn bus(&self) -> &EventBus {
        self.modules.bus()
    }

    pub fn modules(&self) -> &ModuleManager {
        &self.modules
    }

    /// Where the player looks for the server; handlers use [`rotation::RotationCtx`].
    pub fn rotations(&self) -> RotationManager {
        self.bus().shared()
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}
