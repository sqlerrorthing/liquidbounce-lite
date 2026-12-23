use configuration::{Config, Modes};
use events::Ctx;
use module::{Module, handlers, module};

use crate::action::{ActionCtx, PlayerAction};
use crate::event::PlayerUpdateEvent;

/// How much brighter it gets each tick, on the scale of the game's brightness option.
const GAMMA_STEP: f32 = 0.1;

/// Raises the game's brightness option, further than the options go.
#[derive(Config, Debug, Clone, Copy)]
pub struct Gamma {
    #[config(range = 1..=15, default = 15)]
    pub brightness: u32,
    /// How much was added so far.
    #[config(skip)]
    added: f32,
}

#[derive(Config, Debug, Clone, Copy)]
pub enum FullBrightMode {
    Gamma(Gamma),
    /// Gives you the effect, without telling the server.
    NightVision,
}

/// Lets you see in the dark.
#[module(category = Render)]
#[derive(Debug)]
pub struct FullBright {
    pub mode: Modes<FullBrightMode>,
    /// Whether the player has the effect from this module.
    #[config(skip)]
    night_vision: bool,
}

impl Module for FullBright {
    fn on_disabled(&mut self, cx: &mut Ctx<'_, Self>) {
        self.end_modes(None, cx);
    }
}

#[handlers]
impl FullBright {
    #[on(PlayerUpdateEvent)]
    fn brighten(&mut self, cx: &mut Ctx<'_, Self>) {
        let mode = *self.mode.get();
        self.end_modes(Some(mode), cx);
        match self.mode.get_mut() {
            #[allow(clippy::cast_precision_loss)]
            FullBrightMode::Gamma(gamma) => {
                gamma.added = (gamma.added + GAMMA_STEP).min(gamma.brightness as f32);
            }
            FullBrightMode::NightVision => {
                self.night_vision = true;
                cx.act(PlayerAction::SetNightVision(true));
            }
        }
    }
}

impl FullBright {
    /// Undoes what the modes other than `current` did.
    fn end_modes(&mut self, current: Option<FullBrightMode>, cx: &Ctx<'_, Self>) {
        if !matches!(current, Some(FullBrightMode::Gamma(_)))
            && let Some(FullBrightMode::Gamma(gamma)) = self.mode.mode_mut(0)
        {
            gamma.added = 0.0;
        }
        if !matches!(current, Some(FullBrightMode::NightVision))
            && std::mem::take(&mut self.night_vision)
        {
            cx.act(PlayerAction::SetNightVision(false));
        }
    }

    /// What to use instead of `option`, the brightness that the user has set.
    #[allow(clippy::cast_precision_loss)]
    pub fn gamma(&self, option: f32) -> f32 {
        match self.mode.get() {
            FullBrightMode::Gamma(gamma) => {
                (option + gamma.added).min(option.max(gamma.brightness as f32))
            }
            FullBrightMode::NightVision => option,
        }
    }
}
