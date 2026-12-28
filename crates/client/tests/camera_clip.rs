use client::Client;
use client::event::{
    KeyboardKeyEvent, MouseScrollEvent, MouseScrollInHotbarEvent, Perspective, PerspectiveEvent,
};
use client::modules::render::{CameraClip, FreeLook};
use module::{Input, InputAction, Key, keys};

/// A tick of the game after `last`.
fn tick(client: &Client, last: PerspectiveEvent, perspective: Perspective) -> PerspectiveEvent {
    client.bus().post(PerspectiveEvent {
        last_perspective: last.perspective,
        last_distance: last.distance,
        ..PerspectiveEvent::new(perspective, 4.0)
    })
}

/// Turns the wheel. Whether the hotbar slot stays.
fn scroll(client: &Client, vertical: f64) -> bool {
    client.bus().post(MouseScrollEvent {
        horizontal: 0.0,
        vertical,
        screen_open: false,
        cancelled: false,
    });
    let event = MouseScrollInHotbarEvent { cancelled: false };
    client.bus().post(event).cancelled
}

#[test]
fn moves_back_from_the_player_with_every_tick() {
    let client = Client::new();
    let clip = client.modules().get::<CameraClip>().unwrap();
    clip.enable();
    clip.write().unwrap().camera_distance = 10.0;

    let start = PerspectiveEvent::new(Perspective::FirstPerson, 4.0);
    let first = tick(&client, start, Perspective::ThirdPersonBack);
    assert!(first.no_clip);
    assert_eq!((first.last_distance, first.distance), (0.0, 6.0));
    let second = tick(&client, first, Perspective::ThirdPersonBack);
    assert_eq!((second.last_distance, second.distance), (6.0, 8.4));
    let front = tick(&client, second, Perspective::ThirdPersonFront);
    assert_eq!((front.last_distance, front.distance), (0.0, 6.0));

    clip.write().unwrap().animation.enabled = false;
    let still = tick(&client, start, Perspective::FirstPerson);
    assert_eq!(still.distance, 10.0);
}

#[test]
fn the_wheel_changes_the_distance() {
    let client = Client::new();
    let clip = client.modules().get::<CameraClip>().unwrap();
    clip.enable();
    let distance = || clip.read().unwrap().distance();
    let show = |perspective| {
        tick(
            &client,
            PerspectiveEvent::new(perspective, 4.0),
            perspective,
        );
    };
    show(Perspective::ThirdPersonBack);
    assert!(!scroll(&client, 1.0), "the modifier is not held");
    clip.write().unwrap().scroll_adjust.modifier = None;
    assert!(scroll(&client, 10.0));
    assert_eq!(distance(), 7.0);
    scroll(&client, -100.0);
    assert_eq!(distance(), 1.0);

    show(Perspective::FirstPerson);
    assert_eq!(distance(), 4.0);
    assert!(!scroll(&client, 1.0));

    clip.write().unwrap().scroll_adjust.remember_scrolled = true;
    show(Perspective::ThirdPersonBack);
    scroll(&client, 10.0);
    let control = Key::keyboard(keys::LEFT_CONTROL);
    clip.write().unwrap().scroll_adjust.modifier = Some(control);
    let release = Input::key(control.code, InputAction::Release);
    client.bus().post(KeyboardKeyEvent::new(release, 0, false));
    assert_eq!(clip.read().unwrap().camera_distance, 7.0);

    let mut write = clip.write().unwrap();
    write.scroll_adjust.modifier = None;
    write.scroll_adjust.require_free_look = true;
    drop(write);
    assert!(!scroll(&client, 1.0));
    client.modules().get::<FreeLook>().unwrap().enable();
    assert!(scroll(&client, 1.0));
}
