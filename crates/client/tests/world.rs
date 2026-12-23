//! The modules that interact with the world.

use client::action::PlayerAction;
use client::event::{BlockBreakingEvent, InventoryEvent, StopBreakingEvent};
use client::item::Tool;
use client::modules::player::FastExp;
use client::modules::world::{AutoTool, Filter, ToolSelector};
use client::{Client, registry};
use module::ModuleHandle;

fn auto_tool() -> (Client, ModuleHandle<AutoTool>) {
    let client = Client::new();
    let auto_tool = client.modules().get::<AutoTool>().unwrap();
    auto_tool.enable();
    (client, auto_tool)
}

const HAND: Tool = Tool {
    destroy_speed: 1.0,
    efficiency: 0,
    silk_touch: 0,
    durability: 0,
    max_damage: 0,
};

fn pickaxe(durability: u32) -> Tool {
    Tool {
        destroy_speed: 8.0,
        durability,
        max_damage: 1561,
        ..HAND
    }
}

/// Breaks stone with tools in some of the slots.
fn stone(tools: &[(usize, Tool)]) -> BlockBreakingEvent {
    let mut slots = [HAND; 36];
    for (slot, tool) in tools {
        slots[*slot] = *tool;
    }
    BlockBreakingEvent {
        block: "minecraft:stone".into(),
        position: [1, 2, 3],
        age: 100,
        sneaking: false,
        creative: false,
        slots,
        selected_slot: 0,
        bed_distance: None,
    }
}

/// The slot that is used after a tick of breaking.
fn used(client: &Client, event: &BlockBreakingEvent) -> Option<usize> {
    client.hotbar().reset();
    client.bus().post(event.clone());
    client.hotbar().slot()
}

#[test]
fn picks_the_fastest_tool() {
    let (client, auto_tool) = auto_tool();
    let efficient = Tool {
        efficiency: 3,
        ..pickaxe(100)
    };
    assert_eq!(used(&client, &stone(&[(4, pickaxe(100))])), Some(4));
    let both = stone(&[(4, pickaxe(100)), (7, efficient)]);
    assert_eq!(used(&client, &both), Some(7));

    let worn = stone(&[(4, pickaxe(2)), (20, pickaxe(100))]);
    assert_eq!(used(&client, &worn), Some(0), "not the inventory's");
    if let ToolSelector::Dynamic(mode) = auto_tool.write().unwrap().tool_selector.get_mut() {
        mode.ignore_durability = true;
    }
    assert_eq!(used(&client, &worn), Some(4));

    let mut creative = both.clone();
    creative.creative = true;
    assert_eq!(used(&client, &creative), None);

    // The nearest one of the same.
    let mut same = stone(&[(1, pickaxe(9)), (5, pickaxe(9)), (8, pickaxe(9))]);
    same.selected_slot = 6;
    assert_eq!(used(&client, &same), Some(5));
    same.selected_slot = 8;
    assert_eq!(used(&client, &same), Some(8));
}

#[test]
fn keeps_the_tool_for_a_while() {
    let (client, auto_tool) = auto_tool();
    auto_tool.write().unwrap().swap_back_delay = 3;
    client.bus().post(stone(&[(4, pickaxe(100))]));
    for _ in 0..3 {
        client.start_tick();
        assert_eq!(client.hotbar().slot(), Some(4));
    }
    client.start_tick();
    assert_eq!(client.hotbar().slot(), None);

    client.bus().post(stone(&[(4, pickaxe(100))]));
    auto_tool.disable();
    assert_eq!(client.hotbar().slot(), None);
    client.hotbar().select::<FastExp>(2, 5);
    auto_tool.enable();
    auto_tool.disable();
    assert_eq!(client.hotbar().slot(), Some(2), "someone else's");
}

#[test]
fn waits_once_for_each_block() {
    let (client, auto_tool) = auto_tool();
    auto_tool.write().unwrap().switch_delay = 3;
    let mut event = stone(&[(4, pickaxe(100))]);
    let slots: Vec<_> = (0..5)
        .map(|_| {
            event.age += 1;
            used(&client, &event)
        })
        .collect();
    assert_eq!(slots, [None, None, None, Some(4), Some(4)]);
    event.position = [1, 2, 4];
    assert_eq!(used(&client, &event), None);
}

#[test]
fn only_works_where_it_should() {
    let (client, auto_tool) = auto_tool();
    let mut event = stone(&[(4, pickaxe(100))]);

    auto_tool.write().unwrap().blocks = vec!["Stone".into()];
    assert_eq!(used(&client, &event), None);
    auto_tool.write().unwrap().filter = Filter::Whitelist;
    assert_eq!(used(&client, &event), Some(4));

    auto_tool.write().unwrap().require_sneaking = true;
    assert_eq!(used(&client, &event), None);
    event.sneaking = true;
    assert_eq!(used(&client, &event), Some(4));

    auto_tool.write().unwrap().not_during_combat = true;
    assert_eq!(used(&client, &event), Some(4));
    client.combat().attacked();
    assert_eq!(used(&client, &event), None);
    for _ in 0..40 {
        client.start_tick();
    }
    assert_eq!(used(&client, &event), Some(4));

    auto_tool.write().unwrap().require_near_bed.enabled = true;
    assert_eq!(auto_tool.read().unwrap().bed_range(), Some(10.0));
    assert_eq!(used(&client, &event), None);
    event.bed_distance = Some(9.0);
    assert_eq!(used(&client, &event), Some(4));
}

#[test]
fn breaks_some_blocks_with_silk_touch() {
    let (client, auto_tool) = auto_tool();
    let silk = Tool {
        silk_touch: 1,
        destroy_speed: 2.0,
        ..pickaxe(100)
    };
    let mut event = stone(&[(4, pickaxe(100)), (5, silk)]);
    event.block = "minecraft:ender_chest".into();
    assert_eq!(used(&client, &event), Some(4));
    auto_tool.write().unwrap().silk_touch_handler.enabled = true;
    assert_eq!(used(&client, &event), Some(5));
    auto_tool.write().unwrap().silk_touch_handler.filter = Filter::Blacklist;
    assert_eq!(used(&client, &event), Some(4));
    event.block = "minecraft:stone".into();
    assert_eq!(used(&client, &event), Some(4));
}

#[test]
fn static_slot() {
    let (client, auto_tool) = auto_tool();
    let mut module = auto_tool.write().unwrap();
    module.tool_selector.select_name("Static");
    if let ToolSelector::Static(mode) = module.tool_selector.get_mut() {
        mode.slot = 6;
    }
    drop(module);
    assert_eq!(used(&client, &stone(&[(4, pickaxe(100))])), Some(6));
}

fn considers_inventory(
    change: impl FnOnce(&mut client::inventory::InventoryConstraints),
) -> Client {
    let (client, auto_tool) = auto_tool();
    let mut module = auto_tool.write().unwrap();
    module.swap_back_delay = 3;
    if let ToolSelector::Dynamic(mode) = module.tool_selector.get_mut() {
        mode.consider_inventory.enabled = true;
        change(&mut mode.consider_inventory.constraints);
    }
    client
}

const INVENTORY: InventoryEvent = InventoryEvent {
    clickable: true,
    inventory_open: false,
    empty_hotbar_slot: Some(3),
    selected_slot: 0,
    moving: false,
    rotating: false,
    using_item: false,
    breaking: true,
};

fn click(client: &Client, event: InventoryEvent) -> Vec<PlayerAction> {
    client.bus().post(event);
    client.actions().take()
}

#[test]
fn takes_tools_from_the_inventory() {
    let client = considers_inventory(|constraints| {
        constraints.start_delay = 0..=0;
        constraints.click_delay = 0..=0;
        constraints.close_delay = 100..=100;
    });
    let swap = PlayerAction::SwapSlots {
        slot: 20,
        hotbar: 3,
    };
    assert_eq!(click(&client, INVENTORY), []);
    assert_eq!(used(&client, &stone(&[(20, pickaxe(100))])), None);
    assert_eq!(click(&client, INVENTORY), [swap]);

    // It is in the hotbar now, as long as it is needed.
    for tick in 0..6 {
        assert_eq!(used(&client, &stone(&[(3, pickaxe(100))])), Some(3));
        let closes = if tick == 1 {
            vec![PlayerAction::CloseInventory]
        } else {
            vec![]
        };
        assert_eq!(click(&client, INVENTORY), closes);
    }
    client.bus().post(StopBreakingEvent);
    // The first of them still counts as the last one with the tool.
    let actions: Vec<_> = (0..5).map(|_| click(&client, INVENTORY)).collect();
    let back = [swap, PlayerAction::CloseInventory];
    assert_eq!(actions.concat(), back, "goes back");
    assert_eq!(click(&client, INVENTORY), []);
}

#[test]
fn clicks_like_a_player() {
    let client = considers_inventory(|constraints| {
        constraints.start_delay = 200..=200;
        constraints.slot_multiplier = 0.0;
        constraints.requires = [client::inventory::InventoryRequirement::NoMovement]
            .into_iter()
            .collect();
    });
    let breaking = stone(&[(20, pickaxe(100))]);
    let ticks = |event: InventoryEvent| {
        (1..20).find(|_| {
            client.bus().post(breaking.clone());
            !click(&client, event).is_empty()
        })
    };
    let moving = InventoryEvent {
        moving: true,
        ..INVENTORY
    };
    let chest = InventoryEvent {
        clickable: false,
        ..INVENTORY
    };
    assert_eq!(ticks(moving), None);
    assert_eq!(ticks(chest), None);
    assert_eq!(ticks(INVENTORY), Some(5));
}

#[test]
fn names_of_blocks() {
    let names = ["ender_chest".to_owned(), " minecraft:Stone".to_owned()];
    assert!(registry::lists(&names, "minecraft:ender_chest"));
    assert!(registry::lists(&names, "minecraft:stone"));
    assert!(!registry::lists(&names, "minecraft:chest"));
    assert!(!registry::lists(&names, "other:stone"));
}
