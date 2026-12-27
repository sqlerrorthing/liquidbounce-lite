use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use client::event::RotationUpdateEvent;
use client::modules::render::{BodyPart, Rotations};
use client::rotation::smooth::Smoother;
use client::rotation::{
    AimBox, CombatRotationConfig, MovementCorrection, PlayerLook, ProcessContext, RequestPriority,
    RotationConfig, RotationCtx, RotationProcessor, RotationTarget, smooth,
};
use client::{Client, DVec3, DirectionalInput, PlayerView, Rotation};
use module::events::Ctx;
use module::{Module, handlers, module};

/// Aims with the user's settings while it has a rotation.
#[module(category = Fun)]
struct Aim {
    rotations: RotationConfig,
    #[config(skip)]
    at: Option<Rotation>,
}

impl Module for Aim {}

#[handlers]
impl Aim {
    #[on(RotationUpdateEvent)]
    fn aim(&mut self, cx: &mut Ctx<'_, Self>) {
        if let Some(at) = self.at {
            cx.rotate(self.rotations.target(at), RequestPriority::NORMAL);
        }
    }
}

#[module(category = Fun)]
struct Important {
    ticks: u32,
}

impl Module for Important {}

const CAMERA: Rotation = Rotation::new(10.0, 5.0);

fn look(rotation: Rotation) -> PlayerLook {
    PlayerLook {
        view: PlayerView {
            rotation,
            ..PlayerView::default()
        },
        last_rotation: rotation,
        ..PlayerLook::default()
    }
}

fn tick(client: &Client) -> Option<f32> {
    client.rotations().update(client.bus(), look(CAMERA))
}

fn aiming_at(rotation: Rotation) -> Client {
    let client = Client::new();
    client.modules().find("Aim").unwrap().enable();
    client
        .modules()
        .with_mut(|aim: &mut Aim| aim.at = Some(rotation));
    client
}

fn assert_close(a: Rotation, b: Rotation) {
    // A step of the mouse is 0.15 degrees at the default sensitivity.
    assert!(a.distance_to(b) < 0.15, "{a:?} is not {b:?}");
}

#[test]
fn turns_to_the_target_and_back() {
    let target = Rotation::new(100.0, -20.0);
    let client = aiming_at(target);
    let rotations = client.rotations();
    assert_eq!(rotations.current(), None);

    assert_eq!(tick(&client), None);
    assert_close(rotations.current().unwrap(), target);
    assert_eq!(rotations.last(), Some(CAMERA));

    // It keeps aiming for `ticks_until_reset`, then turns back at once: 180° per tick.
    client.modules().with_mut(|aim: &mut Aim| aim.at = None);
    for _ in 0..4 {
        assert_eq!(tick(&client), None);
        assert_close(rotations.current().unwrap(), target);
    }
    assert!((tick(&client).unwrap() - CAMERA.yaw).abs() < 0.001);
    assert_eq!(rotations.current(), None);
    assert!(rotations.active_target().is_none());
    assert_eq!(tick(&client), None);
}

#[test]
fn smooths_and_resets_within_the_threshold() {
    let client = aiming_at(Rotation::new(100.0, 5.0));
    client
        .modules()
        .update(serde_json::json!({ "Aim": { "settings": { "rotations": {
            "angle_smooth": { "Linear": { "horizontal_turn_speed": { "start": 30.0, "end": 30.0 } } },
            "ticks_until_reset": 1,
            "reset_threshold": 40.0,
        } } } }))
        .unwrap();
    let rotations = client.rotations();
    for yaw in [40.0, 70.0, 100.0, 100.0] {
        assert_eq!(tick(&client), None);
        assert_close(rotations.current().unwrap(), Rotation::new(yaw, 5.0));
    }
    client.modules().with_mut(|aim: &mut Aim| aim.at = None);
    assert_eq!(tick(&client), None);
    assert_close(rotations.current().unwrap(), Rotation::new(70.0, 5.0));
    assert!(tick(&client).is_some(), "40 is 30 degrees from the camera");
}

#[test]
fn the_camera_does_not_jump_by_a_full_turn() {
    let client = Client::new();
    let module = client.modules().find("Aim").unwrap();
    module.enable();
    let rotations = client.rotations();
    let camera = |yaw| look(Rotation::new(yaw, 0.0));
    let target = RotationTarget::new(Rotation::new(-170.0, 0.0));
    rotations.request(&module, target, RequestPriority::NORMAL);
    assert_eq!(rotations.update(client.bus(), camera(170.0)), None);
    let current = rotations.current().unwrap();
    assert!((current.yaw - 190.0).abs() < 0.15, "20 degrees, not 340");
    let yaw = rotations.update(client.bus(), camera(-190.0)).unwrap();
    assert!((yaw - 170.0).abs() < 0.001);
}

#[test]
fn the_most_important_request_wins() {
    let client = aiming_at(Rotation::new(90.0, 0.0));
    let important = client.modules().find("Important").unwrap();
    important.enable();
    let rotations = client.rotations();
    let request = |yaw, priority| {
        let mut target = RotationTarget::new(Rotation::new(yaw, 0.0));
        target.ticks_until_reset = 2;
        rotations.request(&important, target, priority);
    };
    let yaw = || {
        assert_eq!(tick(&client), None);
        rotations.current().unwrap().yaw.round()
    };

    request(45.0, RequestPriority::NOT_IMPORTANT);
    assert_eq!(yaw(), 90.0);
    request(45.0, RequestPriority::IMPORTANT_FOR_USAGE_1);
    assert_eq!(yaw(), 45.0);
    assert_eq!(yaw(), 45.0);
    assert_eq!(yaw(), 90.0, "expired");

    // The first one keeps an equal priority.
    request(45.0, RequestPriority::NORMAL);
    assert_eq!(yaw(), 90.0);
    client.modules().find("Aim").unwrap().disable();
    assert_eq!(yaw(), 45.0, "the request of a disabled module ends");
}

#[test]
fn does_not_turn_when_paused_or_in_the_inventory() {
    let client = aiming_at(Rotation::new(90.0, 0.0));
    let rotations = client.rotations();
    rotations.pause_for_at_least(2);
    for _ in 0..2 {
        assert_eq!(tick(&client), None);
        assert_eq!(rotations.current(), None);
    }
    tick(&client);
    assert!(rotations.current().is_some());

    let client = Client::new();
    let module = client.modules().find("Aim").unwrap();
    module.enable();
    let rotations = client.rotations();
    let open = PlayerLook {
        container_open: true,
        ..look(CAMERA)
    };
    for consider in [true, false] {
        let target = RotationTarget::new(Rotation::ZERO).consider_inventory(consider);
        rotations.request(&module, target, RequestPriority::NORMAL);
        assert_eq!(rotations.update(client.bus(), open), None);
        assert_eq!(rotations.current().is_none(), consider);
    }
}

#[test]
fn tells_when_the_target_is_reached() {
    let client = Client::new();
    let module = client.modules().find("Aim").unwrap();
    module.enable();
    let rotations = client.rotations();
    let calls = Arc::new(AtomicU32::new(0));
    let goal = Rotation::new(60.0, 5.0);
    let mut target = {
        let calls = calls.clone();
        // The manager is not locked while it runs.
        let rotations = rotations.clone();
        RotationTarget::new(goal).when_reached(move |rotation| {
            assert_eq!(rotations.current(), Some(rotation));
            calls.fetch_add(1, Ordering::Relaxed);
            rotation.distance_to(goal) < 1.0
        })
    };
    let half: smooth::Linear = smooth::Linear {
        horizontal_turn_speed: 25.0..=25.0,
        vertical_turn_speed: 25.0..=25.0,
    };
    target.processors = vec![Arc::new(half)];
    target.ticks_until_reset = 5;
    rotations.request(&module, target, RequestPriority::NORMAL);
    for expected in [1, 2, 2] {
        tick(&client);
        assert_eq!(calls.load(Ordering::Relaxed), expected);
    }
}

#[test]
fn movement_correction() {
    let goal = Rotation::new(90.0, 0.0);
    for (correction, corrected) in [
        (MovementCorrection::Off, false),
        (MovementCorrection::Strict, true),
        (MovementCorrection::Silent, true),
    ] {
        let client = aiming_at(goal);
        client
            .modules()
            .with_mut(|aim: &mut Aim| aim.rotations = RotationConfig::with_correction(correction));
        tick(&client);
        let rotations = client.rotations();
        assert!(rotations.current().is_some());
        assert_eq!(rotations.corrected().is_some(), corrected);
        assert_eq!(rotations.camera(1.0), None);
    }
}

#[test]
fn change_look_turns_the_camera_with_the_mouse() {
    let client = aiming_at(Rotation::new(90.0, 5.0));
    client.modules().with_mut(|aim: &mut Aim| {
        aim.rotations = RotationConfig::with_correction(MovementCorrection::ChangeLook);
    });
    let rotations = client.rotations();
    rotations.turn(100.0, 0.0);
    tick(&client);
    assert_close(
        rotations.camera(0.5).unwrap(),
        Rotation::new(50.0, CAMERA.pitch),
    );
    rotations.turn(100.0, -20.0);
    assert_close(
        rotations.camera(0.5).unwrap(),
        Rotation::new(65.0, CAMERA.pitch - 3.0),
    );
    // The camera is there already, so it ends at once.
    client.modules().find("Aim").unwrap().disable();
    let camera = rotations.camera(1.0).unwrap();
    assert!(rotations.update(client.bus(), look(camera)).is_some());
    assert_eq!(rotations.camera(1.0), None);
}

#[test]
fn remembers_what_the_server_knows() {
    let client = Client::new();
    let rotations = client.rotations();
    rotations.sent(Rotation::new(370.0, 20.0));
    assert_eq!(rotations.server(), Rotation::new(10.0, 20.0));
    rotations.reset();
    assert_eq!(rotations.server(), Rotation::ZERO);
}

#[test]
fn the_model_blends_with_the_camera() {
    let client = aiming_at(Rotation::new(-170.0, 5.0));
    let rotations = client.rotations();
    let camera = Rotation::new(170.0, 5.0);
    assert_eq!(rotations.model(0.5, camera), camera);
    let update = || rotations.update(client.bus(), look(camera));
    assert_eq!(update(), None);
    assert_close(rotations.model(0.5, camera), Rotation::new(180.0, 5.0));
    assert_eq!(update(), None);
    assert_close(rotations.model(0.5, camera), Rotation::new(190.0, 5.0));
    client.modules().find("Aim").unwrap().disable();
    assert!(update().is_some());
    assert_close(rotations.model(0.5, camera), Rotation::new(180.0, 5.0));
    assert_eq!(update(), None);
    assert_eq!(rotations.model(0.5, camera), camera);

    let modules = client.modules();
    assert!(modules.is_running_and(|r: &Rotations| r.turns(BodyPart::Head)));
}

#[test]
fn rotations_and_directions() {
    let eyes = DVec3::new(1.0, 2.0, 3.0);
    for (to, yaw, pitch) in [
        (DVec3::new(0.0, 0.0, 5.0), 0.0, 0.0),
        (DVec3::new(-5.0, 0.0, 0.0), 90.0, 0.0),
        (DVec3::new(5.0, 0.0, 0.0), -90.0, 0.0),
        (DVec3::new(0.0, -5.0, 5.0), 0.0, 45.0),
        (DVec3::new(0.0, 5.0, 0.0), -90.0, -90.0),
    ] {
        let rotation = Rotation::looking_at(eyes + to, eyes);
        assert_close(rotation, Rotation::new(yaw, pitch));
        let apart = rotation.direction_vector() - to.normalize();
        assert!(apart.length() < 1.0e-6, "{rotation:?}");
    }
}

#[test]
fn silent_correction_keeps_the_direction() {
    let forwards = DirectionalInput {
        forwards: true,
        ..DirectionalInput::default()
    };
    // The camera looks at `turn`, the rotation at 0.
    for turn in (-360..=360).step_by(45) {
        let turn = turn as f32;
        let moved = forwards.turned(turn).movement_yaw(0.0);
        assert_eq!((moved - turn).rem_euclid(360.0), 0.0, "{turn}");
    }
    let still = DirectionalInput::default();
    assert_eq!(still.turned(45.0), still);
}

#[test]
fn smoothers_get_there() {
    let goal = Rotation::new(120.0, -40.0);
    let cx = ProcessContext::default();
    let smoothers: [Box<dyn Smoother>; 4] = [
        Box::new(smooth::Linear {
            horizontal_turn_speed: 20.0..=30.0,
            vertical_turn_speed: 20.0..=30.0,
        }),
        Box::new(smooth::Sigmoid::default()),
        Box::new(smooth::Interpolation::default()),
        Box::new(smooth::Acceleration::default()),
    ];
    for smoother in smoothers {
        let mut cx = cx;
        let mut current = Rotation::ZERO;
        for _ in 0..80 {
            let next = smoother.process(&cx, current, goal);
            cx.last = current;
            cx.last_managed = Some(current);
            current = next;
        }
        assert!(
            current.distance_to(goal) < 3.0,
            "{smoother:?} is at {current:?}"
        );
    }
    let linear = smooth::Linear {
        horizontal_turn_speed: 30.0..=90.0,
        vertical_turn_speed: 30.0..=90.0,
    };
    assert_eq!(
        linear.ticks(&cx, Rotation::ZERO, Rotation::new(90.0, 0.0)),
        2
    );
    assert_eq!(
        linear.ticks(&cx, Rotation::ZERO, Rotation::new(1.0, 0.0)),
        0
    );
    // Already there: nothing to turn by, and no division by zero.
    assert_eq!(linear.process(&cx, goal, goal), goal);
}

#[test]
fn combat_config_adds_processors() {
    let mut config = CombatRotationConfig::default();
    assert_eq!(config.target(Rotation::ZERO).processors.len(), 1);
    config.fail.enabled = true;
    config.short_stop.enabled = true;
    assert_eq!(config.target(Rotation::ZERO).processors.len(), 3);
}

#[test]
fn aim_box() {
    let entity = AimBox {
        eyes: DVec3::new(0.0, 1.6, 0.0),
        min: DVec3::new(-0.3, 0.0, 2.7),
        max: DVec3::new(0.3, 1.8, 3.3),
    };
    assert!((entity.distance() - 2.7).abs() < 1.0e-9);
    assert!(entity.is_looked_at(Rotation::ZERO, 3.0));
    assert!(!entity.is_looked_at(Rotation::ZERO, 2.0));
    assert!(!entity.is_looked_at(Rotation::new(30.0, 0.0), 3.0));
    assert!(!entity.is_looked_at(Rotation::new(180.0, 0.0), 3.0));
}
