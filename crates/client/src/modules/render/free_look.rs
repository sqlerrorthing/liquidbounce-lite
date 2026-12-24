use configuration::Config;
use events::{Ctx, Priority};
use module::{Bind, BindAction, Module, handlers, module};

use crate::Rotation;
use crate::event::{GameTickEvent, MouseRotationEvent, Perspective, PerspectiveEvent};

/// The side of the player that the camera starts on.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookFrom {
    Front,
    #[config(default)]
    Back,
}

/// Looks around without turning you.
#[module(
    category = Render,
    name = "FreeLook",
    bind = Bind::NONE.with_action(BindAction::Hold),
    disable_on_quit
)]
#[derive(Debug)]
pub struct FreeLook {
    pub perspective: LookFrom,
    /// How much faster the mouse turns the camera than the player.
    #[config(range = 0.1..=2.0, default = 1.0)]
    pub sense_boost: f32,
    /// Lets the camera go on over your head and under your feet.
    #[config(default = true)]
    pub no_pitch_limit: bool,
    /// Starts as the player's, with the first tick in a world after the module was enabled.
    #[config(skip)]
    rotation: Option<Rotation>,
}

impl Module for FreeLook {
    fn on_enabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.rotation = None;
    }

    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.rotation = None;
    }
}

#[handlers]
impl FreeLook {
    #[on]
    fn start(&mut self, event: &GameTickEvent) {
        if self.rotation.is_none() {
            self.rotation = event.player.map(|player| player.rotation);
        }
    }

    #[on]
    fn turn(&mut self, event: &mut MouseRotationEvent) {
        let Some(rotation) = &mut self.rotation else {
            return;
        };
        let turn = event.turn();
        rotation.yaw += turn.yaw * self.sense_boost;
        rotation.pitch += turn.pitch * self.sense_boost;
        if !self.no_pitch_limit {
            rotation.pitch = rotation.pitch.clamp(-90.0, 90.0);
        }
        event.cancelled = true;
    }

    /// After [`FreeCam`](super::FreeCam), which shows the first person.
    #[on(priority = Priority::new(-100))]
    fn perspective(&mut self, event: &mut PerspectiveEvent) {
        event.perspective = match self.perspective {
            LookFrom::Front => Perspective::ThirdPersonFront,
            LookFrom::Back => Perspective::ThirdPersonBack,
        };
    }
}

impl FreeLook {
    /// Where the camera looks, as if the player looked there: from the front, the game
    /// turns it around. `None` while it still follows the player.
    pub fn rotation(&self) -> Option<Rotation> {
        self.rotation
    }
}
