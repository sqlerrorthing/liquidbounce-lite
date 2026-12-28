//! Keys and mouse buttons reach the binds.

use client::Client;
use client::event::{KeyboardKeyEvent, MouseButtonEvent};
use module::{Bind, Input, InputAction, Key, keys};

#[test]
fn binds_follow_the_events() {
    let client = Client::new();
    let sprint = client.modules().find("Sprint").unwrap();
    sprint.disable();
    let key = |action, screen_open| {
        let event = KeyboardKeyEvent::new(Input::key(keys::G, action), 0, screen_open);
        client.bus().post(event)
    };

    sprint.set_bind(Bind::hold(keys::G));
    key(InputAction::Press, true);
    assert!(!sprint.is_enabled(), "the key is for the screen");
    key(InputAction::Press, false);
    assert!(sprint.is_enabled());
    key(InputAction::Release, true);
    assert!(!sprint.is_enabled(), "a release always counts");

    sprint.set_bind(Bind::mouse(4));
    let button = Input::mouse(4, InputAction::Press);
    let event = client.bus().post(MouseButtonEvent::new(button, 0, false));
    assert!(sprint.is_enabled());
    assert!(event.presses(Some(Key::mouse(4))));
    assert!(!event.presses(Some(Key::keyboard(4))) && !event.presses(None));
}
