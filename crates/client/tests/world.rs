//! The modules that interact with the world.

use client::Client;
use client::event::BlockBreakingEvent;
use client::item::Tool;
use client::modules::world::AutoTool;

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
