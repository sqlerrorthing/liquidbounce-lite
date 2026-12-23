//! The modules that interact with the world.

use client::event::{BlockBreakingEvent, GameTickEvent, PlayerTeleportEvent, PlayerUpdateEvent};
use client::item::Tool;
use client::modules::world::{AutoTool, Timer, TimerMode};
use client::{Client, MovementKeys, PlayerStatus};

const HAND: Tool = Tool {
    destroy_speed: 1.0,
    efficiency: 0,
    silk_touch: 0,
    durability: 0,
    max_damage: 0,
};
const PICKAXE: Tool = Tool {
    destroy_speed: 8.0,
    durability: 100,
    max_damage: 1561,
    ..HAND
};

/// The slot that `AutoTool` uses for a block with tools in some of the slots.
fn used(block: &str, selected_slot: usize, tools: &[(usize, Tool)]) -> Option<usize> {
    let client = Client::new();
    let auto_tool = client.modules().get::<AutoTool>().unwrap();
    auto_tool.write().unwrap().silk_touch_handler.enabled = true;
    auto_tool.enable();
    let mut slots = [HAND; 36];
    for (slot, tool) in tools {
        slots[*slot] = *tool;
    }
    client.bus().post(BlockBreakingEvent {
        block: block.into(),
        position: [1, 2, 3],
        age: 100,
        sneaking: false,
        creative: false,
        slots,
        selected_slot,
        bed_distance: None,
    });
    client.hotbar().slot()
}

#[test]
fn picks_the_best_tool() {
    let stone = |selected, tools: &[_]| used("minecraft:stone", selected, tools);
    let efficient = Tool {
        efficiency: 3,
        ..PICKAXE
    };
    assert_eq!(stone(0, &[(4, PICKAXE), (7, efficient)]), Some(7));
    assert_eq!(stone(8, &[(4, PICKAXE), (7, PICKAXE)]), Some(7), "nearest");
    let worn = Tool {
        durability: 2,
        ..efficient
    };
    assert_eq!(stone(0, &[(4, PICKAXE), (7, worn)]), Some(4));
    assert_eq!(stone(0, &[(4, PICKAXE), (20, efficient)]), Some(4));

    let silk = Tool {
        silk_touch: 1,
        ..PICKAXE
    };
    let chest = used("minecraft:ender_chest", 0, &[(4, silk), (7, efficient)]);
    assert_eq!(chest, Some(4));
}

/// Lets the game tick at the requested speed, and returns that.
fn tick(client: &Client, moving: bool) -> f32 {
    let timer = client.timer();
    timer.scale_frame(1.0);
    client.start_tick();
    client.bus().post(GameTickEvent {
        player: None,
        keys: MovementKeys::default(),
    });
    client.bus().post(PlayerUpdateEvent {
        player: PlayerStatus {
            moving,
            ..PlayerStatus::default()
        },
        ..PlayerUpdateEvent::default()
    });
    timer.player_ticked();
    timer.speed()
}

fn timer(mode: &str) -> Client {
    let client = Client::new();
    let timer = client.modules().get::<Timer>().unwrap();
    timer.write().unwrap().mode.select_name(mode);
    timer.enable();
    client
}

#[test]
fn timer_pulses() {
    let client = timer("Pulse");
    let module = client.modules().get::<Timer>().unwrap();
    if let TimerMode::Pulse(mode) = module.write().unwrap().mode.get_mut() {
        mode.normal_speed_ticks = 2;
        mode.boost_speed_ticks = 3;
        mode.on_move = true;
    }
    assert_eq!(tick(&client, false), 1.0, "waits for a move");
    let speeds = [(); 7].map(|()| tick(&client, true));
    assert_eq!(speeds, [0.5, 0.5, 2.0, 2.0, 2.0, 0.5, 0.5]);

    module.disable();
    module.enable();
    assert_eq!(tick(&client, true), 0.5, "starts over");
}

#[test]
fn timer_boosts_with_saved_time() {
    let client = timer("Boost");
    assert_eq!(tick(&client, true), 1.0, "nothing saved");
    for _ in 0..100 {
        tick(&client, false);
    }
    assert_eq!(tick(&client, false), 1.0, "enough saved");
    assert_eq!(client.timer().balance(), 20.0);

    let fast = (0..200).take_while(|_| tick(&client, true) == 1.3).count();
    // Each tick spends 1 - 1 / 1.3 of the 20.
    assert!((85..=90).contains(&fast), "{fast} ticks");
    let ahead = client.timer().balance();
    assert!((-0.5..=0.0).contains(&ahead), "{ahead}");

    for _ in 0..10 {
        tick(&client, false);
    }
    assert_eq!(tick(&client, true), 1.3);
    client.bus().post(PlayerTeleportEvent);
    assert_eq!(client.timer().balance(), 0.0);
}

/// The ticks that run in a frame of the game's loop.
fn frame(client: &Client, ticks: i32) -> i32 {
    let mut index = 0;
    while index < client.timer().frame_ticks(ticks, index) {
        client.timer().player_ticked();
        index += 1;
    }
    index
}

#[test]
fn timer_holds_and_bursts() {
    let client = timer("Classic");
    let timer = client.timer();
    let module = client.modules().find("Timer").unwrap();
    timer.hold(&module, 3);
    assert_eq!(frame(&client, 1), 0);
    assert!(timer.is_held());
    assert_eq!(timer.burst(10, &(0..=20)), 1, "only what was saved");
    assert_eq!(frame(&client, 1), 0, "still held");
    assert_eq!(timer.burst(10, &(0..=20)), 1);
    assert_eq!(frame(&client, 2), 3, "one held, two extra");
    assert_eq!(timer.balance(), 1.0);
    assert!(!timer.is_held());
    assert_eq!(timer.held_ticks_within(20), 3);
    assert_eq!(timer.held_ticks_within(1), 0);
    assert_eq!(timer.real_ticks(), 4.0);

    timer.hold(&module, u32::MAX);
    module.disable();
    assert_eq!(frame(&client, 1), 1, "a hold ends with its module");
}
