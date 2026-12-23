use configuration::{Config, Modes};
use events::Ctx;
use module::{Module, handlers, module};

use crate::event::ServerRotationEvent;
use crate::rotation::{RequestPriority, RotationConfig, RotationCtx};

/// Turns back from the server's rotation like the player would.
#[derive(Config, Debug)]
pub struct ResetRotation {
    pub rotations: RotationConfig,
}

#[derive(Config, Debug)]
pub enum NoRotateSetMode {
    /// Accepts the rotation, and looks where the camera does right after.
    SilentAccept,
    /// Accepts the rotation, and turns back from it.
    ResetRotation(ResetRotation),
}

/// Prevents the server from turning your head.
#[module(category = Player, tag = "mode")]
#[derive(Debug)]
pub struct NoRotateSet {
    pub mode: Modes<NoRotateSetMode>,
}

impl Module for NoRotateSet {}

#[handlers]
impl NoRotateSet {
    #[on]
    fn keep_camera(&mut self, event: &mut ServerRotationEvent, cx: &mut Ctx<'_, Self>) {
        event.keep_camera = true;
        if let NoRotateSetMode::ResetRotation(mode) = self.mode.get() {
            let target = mode.rotations.target(event.rotation);
            cx.rotate(
                target.consider_inventory(true),
                RequestPriority::NOT_IMPORTANT,
            );
        }
    }
}
