use events::{EventListener, Priority, Subscriber};
use module::{Input, InputAction, ModuleManager};

use crate::event::{KeyboardKeyEvent, MouseButtonEvent};

/// Toggles modules with their binds. Runs before the handlers of modules.
#[derive(Debug)]
pub(crate) struct Binds(pub(crate) ModuleManager);

impl EventListener for Binds {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.on_priority::<KeyboardKeyEvent>(Priority::HIGHEST, |binds, event, _| {
            binds.apply(event.input(), event.screen_open);
        });
        sub.on_priority::<MouseButtonEvent>(Priority::HIGHEST, |binds, event, _| {
            binds.apply(event.input(), event.screen_open);
        });
    }
}

impl Binds {
    fn apply(&self, input: Input, screen_open: bool) {
        // Releases always count, or a module could stay enabled that a key holds.
        if input.action == InputAction::Release || !screen_open {
            self.0.handle_input(input);
        }
    }
}
