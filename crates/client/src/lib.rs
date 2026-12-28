//! The client, without the game: the [events](event) the game's hooks emit, the
//! [modules] that handle them, and the [`Client`] both sides share.
//!
//! Modules get events, and ask the game for the rest through [`world`]. The `minecraft` crate
//! patches the game, emits the events from it, and carries out what modules want.

mod aabb;
pub mod action;
pub mod blink;
pub mod clicking;
pub mod combat;
mod easing;
pub mod event;
pub mod game;
pub mod hotbar;
pub mod hud;
pub mod input;
pub mod inventory;
pub mod item;
mod math;
pub mod modules;
mod movement;
pub mod packet;
pub mod registry;
pub mod render;
pub mod request;
pub mod rotation;
pub mod server;
pub mod target;
pub mod timer;
pub mod weapon;
pub mod world;
pub mod multiplayer;
pub mod chronometer;

use std::sync::OnceLock;

use action::PlayerActions;
use combat::CombatManager;
use event::WorldChangeEvent;
use events::{EventBus, Registration};
use hotbar::SilentHotbar;
use hud::Notifications;
use input::{Binds, InputTracker};
use inventory::InventoryManager;
use module::ModuleManager;

pub use aabb::Aabb;
pub use easing::Easing;
pub use glam::{DVec3, Mat4, Quat, Vec2, Vec3};
pub use math::Rotation;
pub use movement::{
    DirectionalInput, MovementKeys, PlayerState, PlayerStatus, PlayerView, UsedItem,
};
use rotation::RotationManager;
use server::ServerObserver;
use timer::Timer;

/// The event bus and the modules registered on it.
#[derive(Debug)]
pub struct Client {
    modules: ModuleManager,
    _binds: Registration<Binds>,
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
        Self {
            _binds: modules.bus().register(Binds(modules.clone())),
            modules,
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

    /// The hotbar slot the player uses for the server.
    pub fn hotbar(&self) -> SilentHotbar {
        self.bus().shared()
    }

    /// How fast the game runs.
    pub fn timer(&self) -> Timer {
        self.bus().shared()
    }

    /// Whether the player may attack.
    pub fn combat(&self) -> CombatManager {
        self.bus().shared()
    }

    /// How well the server keeps up.
    pub fn server(&self) -> ServerObserver {
        self.bus().shared()
    }

    /// What the user did with the mouse and the keys lately.
    pub fn input(&self) -> InputTracker {
        self.bus().shared()
    }

    /// What the player does in the inventory.
    pub fn inventory(&self) -> InventoryManager {
        self.bus().shared()
    }

    /// What the HUD tells the user.
    pub fn notifications(&self) -> Notifications {
        self.bus().shared()
    }

    /// What modules want the player to do.
    pub fn actions(&self) -> PlayerActions {
        self.bus().shared()
    }

    /// Called by the game when a tick starts, before its events: what modules asked for
    /// some ticks ends in time.
    pub fn start_tick(&self) {
        self.hotbar().tick();
        self.timer().tick();
        self.combat().tick();
        self.inventory().tick();
    }

    /// Called by the game when the player leaves a world or enters another one: nothing
    /// that modules asked for is left, and they get a [`WorldChangeEvent`].
    pub fn change_world(&self) {
        self.rotations().reset();
        self.hotbar().reset();
        self.timer().change_world();
        self.combat().change_world(&self.timer());
        self.inventory().reset();
        self.actions().take();
        self.bus().post(WorldChangeEvent);
    }

    /// Called by the game when the player leaves the server, after
    /// [`change_world`](Self::change_world).
    pub fn disconnect(&self) {
        self.server().disconnected();
        self.modules.on_disconnect();
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}
