use client::event::{
    GameTickEvent, HealthUpdateEvent, MouseRotationEvent, MovementInputEvent, Perspective,
    PerspectiveEvent, PlayerMoveEvent, PlayerTeleportEvent, PlayerTickEvent, WorldChangeEvent,
};
use client::modules::render::{Camera, CancelOn, FreeCam};
use client::rotation::PlayerLook;
use client::{Client, DVec3, DirectionalInput, MovementKeys, PlayerView, Rotation};
use module::ModuleHandle;

const BODY: PlayerView = PlayerView {
    eyes: DVec3::new(10.0, 65.0, -3.0),
    rotation: Rotation::new(0.0, 20.0),
};

const NO_KEYS: MovementKeys = MovementKeys {
    input: DirectionalInput {
        forwards: false,
        backwards: false,
        left: false,
        right: false,
    },
    jump: false,
    sneak: false,
};

const FORWARDS: MovementKeys = MovementKeys {
    input: DirectionalInput {
        forwards: true,
        ..NO_KEYS.input
    },
    ..NO_KEYS
};

fn tick(client: &Client, keys: MovementKeys) {
    client.bus().post(GameTickEvent {
        player: Some(BODY),
        keys,
    });
}

/// A client whose camera has just left the body.
fn free() -> (Client, ModuleHandle<FreeCam>) {
    let client = Client::new();
    let free_cam = client.modules().get::<FreeCam>().unwrap();
    free_cam.enable();
    tick(&client, NO_KEYS);
    (client, free_cam)
}

fn camera(free_cam: &ModuleHandle<FreeCam>) -> Option<Camera> {
    free_cam.read().unwrap().camera().copied()
}

fn assert_near(a: DVec3, b: DVec3) {
    let is_near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    assert!(
        is_near(a.x, b.x) && is_near(a.y, b.y) && is_near(a.z, b.z),
        "{a:?} is not {b:?}"
    );
}

#[test]
fn camera_starts_at_the_eyes_and_ends_with_the_module() {
    let client = Client::new();
    let free_cam = client.modules().get::<FreeCam>().unwrap();
    free_cam.enable();
    client.bus().post(GameTickEvent {
        player: None,
        keys: NO_KEYS,
    });
    assert_eq!(camera(&free_cam), None, "not in a world");

    tick(&client, FORWARDS);
    let started = camera(&free_cam).unwrap();
    assert_eq!(started.position, BODY.eyes);
    assert_eq!(started.last_position, BODY.eyes);
    assert_eq!(started.rotation, BODY.rotation);

    free_cam.disable();
    assert_eq!(camera(&free_cam), None);
}

#[test]
fn keys_move_the_camera_where_it_looks() {
    let (client, free_cam) = free();
    free_cam.write().unwrap().speed = 0.5;
    tick(&client, FORWARDS);
    let moved = camera(&free_cam).unwrap();
    assert_near(moved.position, DVec3::new(10.0, 65.0, -2.5));
    assert_near(moved.position_at(0.5), DVec3::new(10.0, 65.0, -2.75));

    // 600 steps of the mouse are 90 degrees: it looks at -X now.
    let event = client.bus().post(MouseRotationEvent {
        delta_x: 600.0,
        delta_y: 10_000.0,
        cancelled: false,
    });
    assert!(event.cancelled, "the body does not turn");
    assert_eq!(
        camera(&free_cam).unwrap().rotation,
        Rotation::new(90.0, 90.0)
    );
    tick(
        &client,
        MovementKeys {
            jump: true,
            ..FORWARDS
        },
    );
    assert_near(
        camera(&free_cam).unwrap().position,
        DVec3::new(9.5, 65.5, -2.5),
    );

    // It stops at once, without gliding on.
    tick(&client, NO_KEYS);
    let stopped = camera(&free_cam).unwrap();
    assert_eq!(stopped.position, stopped.last_position);
}

#[test]
fn body_stands_still() {
    let (client, free_cam) = free();
    let keys = MovementKeys {
        jump: true,
        sneak: true,
        ..FORWARDS
    };
    let input = || client.bus().post(MovementInputEvent { keys }).keys;
    assert_eq!(input(), NO_KEYS);

    free_cam.write().unwrap().keep_sneaking = true;
    assert_eq!(
        input(),
        MovementKeys {
            sneak: true,
            ..NO_KEYS
        }
    );

    free_cam.disable();
    assert_eq!(input(), keys);
}

#[test]
fn shows_the_first_person() {
    let (client, free_cam) = free();
    let perspective = || {
        let perspective = Perspective::ThirdPersonBack;
        client
            .bus()
            .post(PerspectiveEvent::new(perspective, 4.0))
            .perspective
    };
    assert_eq!(perspective(), Perspective::FirstPerson);
    free_cam.disable();
    assert_eq!(perspective(), Perspective::ThirdPersonBack);
}

#[test]
fn teleport_stops_short_of_the_target() {
    let (_client, free_cam) = free();
    free_cam
        .write()
        .unwrap()
        .teleport_camera(DVec3::new(20.0, 65.0, -3.0));
    assert_near(
        camera(&free_cam).unwrap().position,
        DVec3::new(19.0, 65.0, -3.0),
    );
}

#[test]
fn interacts_unless_switched_off() {
    let (_client, free_cam) = free();
    assert!(free_cam.read().unwrap().interacts());
    free_cam.write().unwrap().allow_camera_interact.enabled = false;
    assert!(!free_cam.read().unwrap().interacts());
}

#[test]
fn body_turns_to_what_the_camera_looks_at() {
    let (client, free_cam) = free();
    let target = DVec3::new(4.0, 63.0, 5.0);
    let update = |crosshair| {
        for _ in 0..40 {
            let look = PlayerLook {
                view: BODY,
                last_rotation: BODY.rotation,
                crosshair,
                ..PlayerLook::default()
            };
            let _ = client.rotations().update(client.bus(), look);
        }
        client.rotations().current()
    };
    assert_eq!(update(None), None, "nothing to look at");
    let current = update(Some(target)).unwrap();
    let expected = Rotation::looking_at(target, BODY.eyes);
    assert!(current.distance_to(expected) < 0.5, "{current:?}");
    assert_eq!(camera(&free_cam).unwrap().rotation, BODY.rotation);

    free_cam
        .write()
        .unwrap()
        .allow_camera_interact
        .inner
        .look_at = false;
    assert_eq!(update(Some(target)), None, "turns back");

    free_cam
        .write()
        .unwrap()
        .allow_camera_interact
        .inner
        .look_at = true;
    assert!(update(Some(target)).is_some());
    free_cam.disable();
    assert_eq!(update(Some(target)), None);
}

#[test]
fn cancels_on_chosen_events() {
    fn post(client: &Client, reason: CancelOn, happens: bool) {
        let bus = client.bus();
        match reason {
            CancelOn::Damage => {
                bus.post(HealthUpdateEvent {
                    health: if happens { 15.0 } else { 20.0 },
                    previous_health: 18.0,
                });
            }
            CancelOn::Teleport => {
                if happens {
                    bus.post(PlayerTeleportEvent);
                }
            }
            CancelOn::Move => {
                let movement = DVec3::new(if happens { 0.1 } else { 0.0 }, -0.08, 0.0);
                bus.post(PlayerMoveEvent { movement });
            }
            CancelOn::Liquid => {
                bus.post(PlayerTickEvent { in_liquid: happens });
            }
        }
    }

    for reason in [
        CancelOn::Damage,
        CancelOn::Teleport,
        CancelOn::Move,
        CancelOn::Liquid,
    ] {
        let (client, free_cam) = free();
        post(&client, reason, true);
        assert!(free_cam.is_enabled(), "{reason:?} is not chosen");
        free_cam.write().unwrap().cancel_on.insert(reason);
        post(&client, reason, false);
        assert!(free_cam.is_enabled(), "{reason:?} did not happen");
        post(&client, reason, true);
        assert!(!free_cam.is_enabled(), "{reason:?} happened");
        assert_eq!(camera(&free_cam), None);
    }
}

#[test]
fn ends_with_the_world() {
    let (client, free_cam) = free();
    client.bus().post(WorldChangeEvent);
    assert!(!free_cam.is_enabled());
}
