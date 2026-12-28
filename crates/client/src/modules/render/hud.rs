use events::Ctx;
use module::{Module, ModuleCtx, ModuleToggled, handlers, module};

use crate::event::{GameTickEvent, KeyboardKeyEvent};
use crate::hud::{Elements, Notifications, Severity, TabGuiState};

/// Shows information over the game. Its elements are arranged in the tab HUD of the
/// menu.
#[module(category = Render, name = "HUD", enabled, hidden)]
#[derive(Debug)]
pub struct Hud {
    /// The size of the elements.
    #[config(range = 0.5..=2.0, step = 0.05, default = 1.0, suffix = "x")]
    pub scale: f32,
    /// The editor has these.
    #[config(visible = Self::never)]
    pub elements: Elements,
    #[config(skip)]
    tab_gui: TabGuiState,
    #[config(skip)]
    in_game: bool,
}

impl Module for Hud {}

impl Hud {
    fn never(&self) -> bool {
        false
    }

    pub(crate) fn tab_gui(&self) -> &TabGuiState {
        &self.tab_gui
    }
}

#[handlers]
impl Hud {
    #[on]
    fn tick(&mut self, event: &GameTickEvent) {
        self.in_game = event.player.is_some();
    }

    /// Not for hidden modules, nor for those that a config enables when the game starts.
    #[on]
    fn toggled(&mut self, event: &ModuleToggled, cx: &mut Ctx<'_, Self>) {
        if !self.in_game || event.hidden {
            return;
        }
        let (title, severity) = if event.enabled {
            ("Enabled", Severity::Enabled)
        } else {
            ("Disabled", Severity::Disabled)
        };
        let notifications: Notifications = cx.bus().shared();
        notifications.push(title, event.name, severity);
    }

    #[on]
    fn navigate(&mut self, event: &KeyboardKeyEvent, cx: &mut Ctx<'_, Self>) {
        if self.in_game
            && !event.screen_open
            && self.elements.shows_key(TabGuiState::COMPONENT)
            && let Some(modules) = cx.modules()
        {
            self.tab_gui.input(event.input(), &modules);
        }
    }
}
