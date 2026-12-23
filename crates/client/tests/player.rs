//! The modules that act for the player.

use client::action::{MovePacket, PlayerAction};
use client::event::{EquipmentEvent, MovementInputEvent, PlayerUpdateEvent, ServerRotationEvent};
use client::item::{Equipment, Hand, ItemKind, Stack};
use client::modules::movement::{NoPush, PushBy};
use client::modules::player::{
    FastExp, FastUse, FastUseMode, NoRotateSet, NoSlotSet, UseCondition,
};
use client::rotation::PlayerLook;
use client::{
    Client, DVec3, DirectionalInput, MovementKeys, PlayerStatus, PlayerView, Rotation, UsedItem,
};
use module::BindAction;

fn update(client: &Client, event: PlayerUpdateEvent) -> Vec<PlayerAction> {
    client.start_tick();
    client.bus().post(event);
    client.actions().take()
}

fn eating(ticks: u32) -> PlayerUpdateEvent {
    PlayerUpdateEvent {
        player: PlayerStatus {
            on_ground: true,
            used_item: Some(UsedItem {
                consumable: true,
                ticks,
                ..UsedItem::default()
            }),
            ..PlayerStatus::default()
        },
        ..PlayerUpdateEvent::default()
    }
}

const FINISH: [PlayerAction; 2] = [
    PlayerAction::SendMovement {
        packet: MovePacket::Full,
        count: 20,
    },
    PlayerAction::ReleaseItem,
];

#[test]
fn no_push_stops_sinking() {
    let client = Client::new();
    let no_push = client.modules().get::<NoPush>().unwrap();
    no_push.enable();
    let sinking = PlayerUpdateEvent {
        player: PlayerStatus {
            in_liquid: true,
            velocity: DVec3::new(0.1, -0.2, 0.3),
            ..PlayerStatus::default()
        },
        ..PlayerUpdateEvent::default()
    };
    assert_eq!(update(&client, sinking), [], "not by default");

    no_push.write().unwrap().no_push_by.insert(PushBy::Sinking);
    let floats = PlayerAction::SetVelocity(DVec3::new(0.1, 0.0, 0.3));
    assert_eq!(update(&client, sinking), [floats]);
    let mut dives = sinking;
    dives.keys.sneak = true;
    assert_eq!(update(&client, dives), []);
    let mut rises = sinking;
    rises.player.velocity.y = 0.2;
    assert_eq!(update(&client, rises), []);
}

#[test]
fn fast_use_finishes_at_once() {
    let client = Client::new();
    let fast_use = client.modules().get::<FastUse>().unwrap();
    fast_use.enable();
    assert_eq!(update(&client, PlayerUpdateEvent::default()), []);
    assert_eq!(update(&client, eating(1)), FINISH);

    let mut jumping = eating(1);
    jumping.player.on_ground = false;
    assert_eq!(update(&client, jumping), []);
    fast_use
        .write()
        .unwrap()
        .conditions
        .remove(&UseCondition::NotInTheAir);
    assert_eq!(update(&client, jumping), FINISH);

    let mut blocking = eating(1);
    blocking.player.used_item.as_mut().unwrap().consumable = false;
    assert_eq!(update(&client, blocking), []);
}

#[test]
fn fast_use_waits_with_another_timer() {
    let client = Client::new();
    let fast_use = client.modules().get::<FastUse>().unwrap();
    fast_use.enable();
    if let FastUseMode::Immediate(mode) = fast_use.write().unwrap().mode.get_mut() {
        mode.delay = 2;
        mode.timer = 0.5;
    }
    assert_eq!(update(&client, eating(1)), []);
    assert_eq!(client.timer().speed(), 0.5);
    assert_eq!(update(&client, eating(2)), []);
    assert_eq!(update(&client, eating(3)), FINISH);

    // Stopping in between starts over.
    assert_eq!(update(&client, eating(1)), []);
    assert_eq!(update(&client, PlayerUpdateEvent::default()), []);
    assert_eq!(update(&client, eating(1)), []);
    for _ in 0..4 {
        update(&client, PlayerUpdateEvent::default());
    }
    assert_eq!(client.timer().speed(), 1.0);
}

#[test]
fn fast_use_waits_for_the_consume_time() {
    let client = Client::new();
    let fast_use = client.modules().get::<FastUse>().unwrap();
    fast_use.enable();
    fast_use.write().unwrap().mode.select_name("ItemUseTime");
    assert_eq!(update(&client, eating(14)), []);
    assert_eq!(update(&client, eating(15)), FINISH);
}

#[test]
fn fast_use_exchanges_crossbows() {
    let client = Client::new();
    let fast_use = client.modules().get::<FastUse>().unwrap();
    fast_use.enable();
    fast_use.write().unwrap().mode.select_name("Crossbow");
    let mut event = eating(1);
    event.player.used_item = Some(UsedItem {
        kind: ItemKind::Crossbow,
        hand: Hand::Main,
        ..UsedItem::default()
    });
    let uses = |hand| PlayerAction::UseItem {
        hand,
        rotation: None,
    };
    assert_eq!(
        update(&client, event),
        [
            PlayerAction::SwapHands,
            uses(Hand::Off),
            PlayerAction::SwapHands,
            uses(Hand::Main)
        ]
    );
    assert_eq!(update(&client, eating(1)), [], "only crossbows");
}

#[test]
fn fast_use_stands_still() {
    let client = Client::new();
    let fast_use = client.modules().get::<FastUse>().unwrap();
    fast_use.enable();
    fast_use.write().unwrap().stop_input = true;
    let keys = MovementKeys {
        input: DirectionalInput {
            forwards: true,
            ..DirectionalInput::default()
        },
        jump: true,
        sneak: false,
    };
    let input = || client.bus().post(MovementInputEvent { keys }).keys;
    assert_eq!(input(), keys);
    update(
        &client,
        PlayerUpdateEvent {
            use_key: true,
            ..PlayerUpdateEvent::default()
        },
    );
    assert!(!input().input.is_moving());
    assert!(input().jump);
}

#[test]
fn no_slot_set_keeps_the_slot() {
    let client = Client::new();
    let post = || {
        let event = client::event::ServerSlotEvent {
            slot: 3,
            cancelled: false,
        };
        client.bus().post(event).cancelled
    };
    assert!(!post());
    client.modules().get::<NoSlotSet>().unwrap().enable();
    assert!(post());
}

#[test]
fn no_rotate_set_keeps_the_camera() {
    let client = Client::new();
    let no_rotate_set = client.modules().get::<NoRotateSet>().unwrap();
    let rotation = Rotation::new(90.0, 30.0);
    let post = || {
        let event = ServerRotationEvent {
            rotation,
            keep_camera: false,
        };
        client.bus().post(event).keep_camera
    };
    assert!(!post());

    no_rotate_set.enable();
    assert!(post());
    assert!(client.rotations().active_target().is_none());

    no_rotate_set
        .write()
        .unwrap()
        .mode
        .select_name("ResetRotation");
    assert!(post());
    let target = client.rotations().active_target().unwrap();
    assert_eq!(target.rotation, rotation);
    assert!(target.consider_inventory);
}

const BOTTLES: Stack = Stack {
    kind: ItemKind::ExperienceBottle,
    count: 64,
    damage: 0,
    max_damage: 0,
    mending: false,
};

/// Bottles in the third slot, and a helmet with this much damage.
fn worn(damage: u32) -> EquipmentEvent {
    let mut equipment = Equipment::default();
    equipment.hotbar[2] = BOTTLES;
    equipment.armor[0] = Stack {
        count: 1,
        damage,
        max_damage: 363,
        mending: true,
        ..Stack::default()
    };
    EquipmentEvent {
        view: PlayerView {
            rotation: Rotation::new(40.0, 10.0),
            ..PlayerView::default()
        },
        equipment,
        ..EquipmentEvent::default()
    }
}

/// A tick in which the server gets to know the rotation. Returns how many bottles are thrown.
fn repair(client: &Client, event: EquipmentEvent) -> usize {
    client.start_tick();
    let look = PlayerLook {
        view: event.view,
        last_rotation: event.view.rotation,
        ..PlayerLook::default()
    };
    let _ = client.rotations().update(client.bus(), look);
    client.bus().post(event);
    let rotation = client.rotations().current();
    client
        .rotations()
        .sent(rotation.unwrap_or(event.view.rotation));
    let actions = client.actions().take();
    for action in &actions {
        let PlayerAction::UseItem {
            hand: Hand::Main,
            rotation: Some(rotation),
        } = action
        else {
            panic!("{action:?}");
        };
        assert!(rotation.pitch > 85.0, "{rotation:?}");
        assert_eq!(client.hotbar().slot(), Some(2));
    }
    actions.len()
}

fn fast_exp() -> (Client, module::ModuleHandle<FastExp>) {
    let client = Client::new();
    let fast_exp = client.modules().get::<FastExp>().unwrap();
    fast_exp.enable();
    (client, fast_exp)
}

#[test]
fn fast_exp_throws_what_the_armor_needs() {
    let (client, fast_exp) = fast_exp();
    assert_eq!(fast_exp.bind().action, BindAction::Hold);
    for _ in 0..50 {
        assert_eq!(repair(&client, worn(100)), 0, "is not worn enough");
    }
    // 300 / 2 / 7
    let thrown: usize = (0..130).map(|_| repair(&client, worn(300))).sum();
    assert!((20..=24).contains(&thrown), "{thrown}");
}

#[test]
fn fast_exp_waits_for_experience() {
    let (client, fast_exp) = fast_exp();
    fast_exp.write().unwrap().throw_mode.select_name("Fast");
    let mut coming = worn(300);
    coming.experience_coming = true;
    let total = |event: EquipmentEvent, ticks: usize| -> usize {
        (0..ticks).map(|_| repair(&client, event)).sum()
    };
    assert_eq!(total(coming, 50), 0, "it may be enough");
    let thrown = total(worn(300), 40);
    assert!(thrown >= 21, "{thrown}");

    let (client, _) = fast_exp_fast();
    let mut thrown = 0;
    while thrown < 21 {
        thrown += repair(&client, worn(300));
    }
    for _ in 0..50 {
        assert_eq!(repair(&client, coming), 0, "waits for the last orb");
    }
    for _ in 0..50 {
        assert_eq!(repair(&client, worn(20)), 0, "is repaired");
    }
}

fn fast_exp_fast() -> (Client, module::ModuleHandle<FastExp>) {
    let (client, module) = fast_exp();
    module.write().unwrap().throw_mode.select_name("Fast");
    (client, module)
}

#[test]
fn fast_exp_throws_without_end_or_rotation() {
    let (client, fast_exp) = fast_exp_fast();
    {
        let mut module = fast_exp.write().unwrap();
        module.rotate.enabled = false;
        module.no_waste.enabled = false;
        module.combat_pause_time = 2;
    }
    for _ in 0..50 {
        let thrown = repair(&client, worn(0));
        assert!((3..=6).contains(&thrown), "{thrown}");
        assert!(client.combat().is_paused());
    }
    assert_eq!(client.rotations().current(), None);

    let mut open = worn(0);
    open.container_open = true;
    assert_eq!(repair(&client, open), 0);
    let mut dead = worn(0);
    dead.dead = true;
    assert_eq!(repair(&client, dead), 0);
    assert_eq!(client.hotbar().slot(), None, "back to the selected slot");
    assert!(!client.combat().is_paused());
}

#[test]
fn silent_slot_lasts_as_asked() {
    let client = Client::new();
    let hotbar = client.hotbar();
    hotbar.select::<FastExp>(4, 1);
    client.start_tick();
    assert_eq!(hotbar.slot(), Some(4));
    client.start_tick();
    assert_eq!(hotbar.slot(), None);

    hotbar.select::<FastExp>(4, 5);
    client.change_world();
    assert_eq!(hotbar.slot(), None);
}
