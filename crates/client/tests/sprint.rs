use client::event::{PlayerJumpEvent, SprintEvent, SprintSource};
use client::modules::{Ignore, Sprint, SprintMode};
use client::{Client, DirectionalInput, PlayerState};

const FORWARDS: DirectionalInput = DirectionalInput {
    forwards: true,
    backwards: false,
    left: false,
    right: false,
};

const LEFT: DirectionalInput = DirectionalInput {
    forwards: false,
    left: true,
    ..FORWARDS
};

fn moving(input: DirectionalInput) -> PlayerState {
    PlayerState {
        input,
        ..PlayerState::default()
    }
}

fn sprints(client: &Client, source: SprintSource, player: PlayerState) -> bool {
    let event = SprintEvent {
        player,
        source,
        sprint: false,
    };
    client.bus().post(event).sprint
}

fn jump_yaw(client: &Client, input: DirectionalInput) -> f32 {
    let event = PlayerJumpEvent {
        player: moving(input),
        motion: 0.42,
        yaw: 10.0,
        cancelled: false,
    };
    client.bus().post(event).yaw
}

#[test]
fn sprints_while_moving() {
    use SprintSource::{Input, MovementTick, Network};
    let client = Client::new();
    let sprint = client.modules().find("sprint").unwrap();
    assert!(!sprints(&client, Input, moving(FORWARDS)), "disabled");

    sprint.enable();
    assert!(sprints(&client, Input, moving(FORWARDS)));
    assert!(sprints(&client, MovementTick, moving(FORWARDS)));
    assert!(!sprints(&client, Network, moving(FORWARDS)));
    assert!(!sprints(&client, Input, PlayerState::default()));

    sprint.disable();
    assert!(!sprints(&client, Input, moving(FORWARDS)));
}

#[test]
fn stops_when_sneaking_or_using_an_item() {
    let client = Client::new();
    client.modules().find("sprint").unwrap().enable();
    let sneaking = PlayerState {
        sneaking: true,
        ..moving(FORWARDS)
    };
    let eating = PlayerState {
        slowed_by_item: true,
        ..moving(FORWARDS)
    };
    for player in [sneaking, eating] {
        assert!(!sprints(&client, SprintSource::MovementTick, player));
        assert!(
            sprints(&client, SprintSource::Input, player),
            "the input must not give the module away"
        );
    }

    client
        .modules()
        .update(serde_json::json!({ "Sprint": { "settings": { "stop_on": ["UsingItem"] } } }))
        .unwrap();
    assert!(sprints(&client, SprintSource::MovementTick, sneaking));
    assert!(!sprints(&client, SprintSource::MovementTick, eating));
}

#[test]
fn omnidirectional_mode_turns_the_jump_boost() {
    let client = Client::new();
    let sprint = client.modules().get::<Sprint>().unwrap();
    sprint.enable();
    assert_eq!(jump_yaw(&client, LEFT), 10.0);
    assert!(!client.modules().is_running_and(Sprint::is_omnidirectional));

    sprint.write().unwrap().mode = SprintMode::Omnidirectional;
    assert_eq!(jump_yaw(&client, LEFT), -80.0);
    assert!(client.modules().is_running_and(Sprint::is_omnidirectional));

    sprint.disable();
    assert_eq!(jump_yaw(&client, LEFT), 10.0);
    assert!(!client.modules().is_running_and(Sprint::is_omnidirectional));
}

#[test]
fn ignored_conditions() {
    let client = Client::new();
    let sprint = client.modules().get::<Sprint>().unwrap();
    sprint.write().unwrap().ignore.insert(Ignore::Hunger);
    assert!(
        !client
            .modules()
            .is_running_and(|s: &Sprint| s.ignores(Ignore::Hunger)),
        "disabled"
    );
    sprint.enable();
    assert!(
        client
            .modules()
            .is_running_and(|s: &Sprint| s.ignores(Ignore::Hunger))
    );
    assert!(
        !client
            .modules()
            .is_running_and(|s: &Sprint| s.ignores(Ignore::Blindness))
    );
}

#[test]
fn movement_yaw_of_every_direction() {
    let yaw = |forwards, backwards, left, right| {
        DirectionalInput {
            forwards,
            backwards,
            left,
            right,
        }
        .movement_yaw(0.0)
    };
    assert_eq!(yaw(true, false, false, false), 0.0);
    assert_eq!(yaw(true, false, true, false), -45.0);
    assert_eq!(yaw(true, false, false, true), 45.0);
    assert_eq!(yaw(false, false, true, false), -90.0);
    assert_eq!(yaw(false, false, false, true), 90.0);
    assert_eq!(yaw(false, true, false, false), 180.0);
    assert_eq!(yaw(false, true, true, false), 225.0);
    assert_eq!(yaw(false, true, false, true), 135.0);
    assert_eq!(yaw(true, true, true, true), 0.0);
}
