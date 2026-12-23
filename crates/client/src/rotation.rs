//! Looking somewhere else than the player's camera; LiquidBounce's `utils.aiming`.
//!
//! A module asks the [`RotationManager`] to look at a [`RotationTarget`], with a
//! [priority](RequestPriority). Every tick the manager turns towards the target of the most
//! important request, as smoothly as the target's [processors](RotationProcessor) want,
//! and turns back to the camera once nobody asks anymore. The game then sends, moves and
//! aims with that rotation instead of the camera's (see [`MovementCorrection`]).
//!
//! How to turn is for the user to choose, with a [`RotationConfig`] among the module's
//! settings:
//!
//! ```
//! use client::event::RotationUpdateEvent;
//! use client::rotation::{RotationConfig, RotationCtx, RequestPriority};
//! use client::{Client, Rotation};
//! use module::events::Ctx;
//! use module::{Module, handlers, module};
//!
//! /// Looks up.
//! #[module(category = Fun)]
//! struct Stargazer {
//!     rotations: RotationConfig,
//! }
//!
//! impl Module for Stargazer {}
//!
//! #[handlers]
//! impl Stargazer {
//!     #[on]
//!     fn look_up(&mut self, event: &RotationUpdateEvent, cx: &mut Ctx<'_, Self>) {
//!         let up = Rotation::new(event.player.rotation.yaw, -90.0);
//!         cx.rotate(self.rotations.target(up), RequestPriority::NORMAL);
//!     }
//! }
//!
//! # use client::rotation::PlayerLook;
//! let client = Client::new();
//! client.modules().find("Stargazer").unwrap().enable();
//! // The game does this every tick:
//! client.rotations().update(client.bus(), PlayerLook::default());
//! let look = client.rotations().current().unwrap();
//! assert!((look.pitch - -90.0).abs() < 0.1);
//! ```

mod config;
mod correction;
mod finding;
mod manager;
mod point;
mod processor;
pub mod smooth;
mod target;

pub use crate::request::RequestPriority;
pub use config::{CombatRotationConfig, RotationConfig};
pub use correction::MovementCorrection;
pub use finding::{Reachable, can_see_box, look_at_box};
pub use manager::{PlayerLook, RotationCtx, RotationManager};
pub use point::{
    AimPoint, BoxPart, DelayedPoint, DynamicOffset, ExemptBestHitVector, GaussianOffset, LazyPoint,
    PointTracker,
};
pub use processor::{Fail, ProcessContext, RotationProcessor, ShortStop};
pub use target::{AimBox, RotationTarget};
