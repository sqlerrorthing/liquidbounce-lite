use client::event::{GameTickEvent, MouseRotationEvent, Perspective, PerspectiveEvent};
use client::modules::render::{FreeCam, FreeLook, LookFrom};
use client::{Client, DVec3, MovementKeys, PlayerView, Rotation};

const PLAYER: PlayerView = PlayerView {
    eyes: DVec3::new(10.0, 65.0, -3.0),
    rotation: Rotation::new(30.0, 20.0),
};

fn tick(client: &Client) {
    client.bus().post(GameTickEvent {
        player: Some(PLAYER),
        keys: MovementKeys::default(),
    });
}

/// Moves the mouse; 100 are 15 degrees. Whether the player does not turn.
fn turn(client: &Client, delta_x: f64, delta_y: f64) -> bool {
    let event = client.bus().post(MouseRotationEvent {
        delta_x,
        delta_y,
        cancelled: false,
    });
    event.cancelled
}

#[test]
fn mouse_turns_the_camera_instead_of_the_player() {
    let client = Client::new();
    let free_look = client.modules().get::<FreeLook>().unwrap();
    let rotation = || free_look.read().unwrap().rotation();
    free_look.enable();
    assert!(!turn(&client, 100.0, 0.0), "the camera has not started");

    tick(&client);
    assert_eq!(rotation(), Some(PLAYER.rotation));
    free_look.write().unwrap().sense_boost = 2.0;
    assert!(turn(&client, 100.0, 400.0));
    tick(&client);
    assert_eq!(rotation(), Some(Rotation::new(60.0, 140.0)));

    free_look.write().unwrap().no_pitch_limit = false;
    turn(&client, 0.0, 10.0);
    assert_eq!(rotation(), Some(Rotation::new(60.0, 90.0)));

    free_look.disable();
    assert_eq!(rotation(), None);
    assert!(!turn(&client, 100.0, 0.0));
}

#[test]
fn shows_the_third_person_even_with_free_cam() {
    let client = Client::new();
    client.modules().get::<FreeCam>().unwrap().enable();
    let free_look = client.modules().get::<FreeLook>().unwrap();
    free_look.enable();
    let perspective = || {
        let perspective = Perspective::FirstPerson;
        client
            .bus()
            .post(PerspectiveEvent::new(perspective, 4.0))
            .perspective
    };
    assert_eq!(perspective(), Perspective::ThirdPersonBack);
    free_look.write().unwrap().perspective = LookFrom::Front;
    assert_eq!(perspective(), Perspective::ThirdPersonFront);
}
