//! What the client's [`InventoryManager`](client::inventory::InventoryManager) gets to know
//! about the inventory, and its clicks.

use std::time::Instant;

use client::inventory::{
    Click, ClickKind, InventoryCommand, InventoryPacket, InventorySettings, InventoryView, Menu,
    MenuSlot, MenuStack, Screen,
};
use client::modules::client::Inventory;
use client::{Client, Vec2};
use patchit::{Env, Result};

use crate::java::JavaList;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::screens::inventory::{
    AbstractContainerScreen, InventoryScreen,
};
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::game::{
    ServerboundContainerClickPacket, ServerboundContainerClosePacket, ServerboundInteractPacket,
    ServerboundUseItemOnPacket,
};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::inventory::{AbstractContainerMenu, ContainerInput, Slot};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::level::Level;
use crate::net::minecraft::world::level::block::state::BlockBehaviour_BlockStateBase;
use crate::player::{local_player, selected_slot};
use crate::status::unsigned;

/// The own menu's id.
const OWN_MENU: i32 = 0;
/// How many clicks to do at once, if they have no delays. The others are for the next frame.
const MAX_CLICKS: usize = 64;

/// Lets the manager go on, if it does not wait for something. Called in every frame.
pub fn update(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<()> {
    let client = Client::get();
    let manager = client.inventory();
    let Some(settings) = settings() else {
        return Ok(());
    };
    for _ in 0..MAX_CLICKS {
        let now = Instant::now();
        if !manager.is_due(now) {
            break;
        }
        let view = env.with_local_frame(32, |env| view(env, minecraft, player))?;
        let Some(command) = manager.run(client.bus(), settings, view, now) else {
            break;
        };
        env.with_local_frame(32, |env| run(env, minecraft, player, command))?;
    }
    Ok(())
}

fn settings() -> Option<InventorySettings> {
    let mut settings = None;
    Client::get().modules().is_running_and(|it: &Inventory| {
        settings = Some(it.settings());
        true
    });
    settings
}

fn view(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<InventoryView> {
    let user: &Player = player.as_ref();
    let living: &LivingEntity = player.as_ref();
    let game_mode = minecraft.game_mode(env)?;
    let movement = player.input(env)?.move_vector(env)?;
    Ok(InventoryView {
        menu: menu(env, user)?,
        screen: screen(env, minecraft)?,
        server_controlled: game_mode.is_server_controlled_inventory(env)?,
        selected_slot: selected_slot(env, player)?,
        moving: movement.x(env)? != 0.0 || movement.y(env)? != 0.0 || living.jumping(env)?,
        rotating: is_rotating(env, player.as_ref())?,
        using_item: living.is_using_item(env)?,
        breaking: game_mode.is_destroying(env)?,
        in_combat: Client::get().combat().is_in_combat(),
    })
}

fn menu(env: &mut Env, player: &Player) -> Result<Menu> {
    let (menu, own) = (player.container_menu(env)?, player.inventory_menu(env)?);
    let inventory = player.get_inventory(env)?;
    let slots = menu.slots(env)?;
    let slots = env.cast_local::<JavaList>(slots)?;
    let slots = (0..slots.size(env)?)
        .map(|index| {
            env.with_local_frame(8, |env| {
                let slot = slots.get(env, index)?;
                let slot = env.cast_local::<Slot>(slot)?;
                let (container, item) = (slot.container(env)?, slot.get_item(env)?);
                #[allow(clippy::cast_precision_loss)]
                let position = Vec2::new(slot.x(env)? as f32, slot.y(env)? as f32);
                Ok(MenuSlot {
                    position,
                    stack: stack(env, &item)?,
                    in_container: !env.is_same_object(&container, &inventory)?,
                })
            })
        })
        .collect::<Result<_>>()?;
    let carried = menu.get_carried(env)?;
    Ok(Menu {
        id: menu.container_id(env)?,
        is_own: env.is_same_object(&menu, &own)?,
        slots,
        carried: stack(env, &carried)?,
    })
}

fn stack(env: &mut Env, stack: &ItemStack) -> Result<MenuStack> {
    if stack.is_empty(env)? {
        return Ok(MenuStack::default());
    }
    Ok(MenuStack {
        item: ItemStack::hash_item_and_components(env, stack)?,
        count: unsigned(stack.get_count(env)?),
    })
}

fn screen(env: &mut Env, minecraft: &Minecraft) -> Result<Screen> {
    let screen = minecraft.gui(env)?.screen(env)?;
    if screen.is_null() {
        return Ok(Screen::None);
    }
    let same = env.new_local_ref(&screen)?;
    Ok(if env.cast_local::<InventoryScreen>(same).is_ok() {
        Screen::Inventory
    } else if env.cast_local::<AbstractContainerScreen>(screen).is_ok() {
        Screen::Container
    } else {
        Screen::Other
    })
}

fn is_rotating(env: &mut Env, player: &Entity) -> Result<bool> {
    let rotations = Client::get().rotations();
    if let Some(rotation) = rotations.current() {
        return Ok(rotations.last() != Some(rotation));
    }
    #[allow(clippy::float_cmp)] // Nothing has changed them.
    Ok(player.get_y_rot(env)? != player.y_rot_o(env)?
        || player.get_x_rot(env)? != player.x_rot_o(env)?)
}

fn run(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    command: InventoryCommand,
) -> Result<()> {
    match command {
        InventoryCommand::Click(click) => self::click(env, minecraft, player, click),
        InventoryCommand::Close => {
            let packet = ServerboundContainerClosePacket::new_int(env, OWN_MENU)?;
            let packet = env.cast_local::<Packet>(packet)?;
            let connection = player.connection(env)?.get_connection(env)?;
            connection.send_packet(env, &packet)?;
            Ok(())
        }
    }
}

fn click(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer, click: Click) -> Result<()> {
    let (input, button) = match click.kind {
        ClickKind::Pickup => (ContainerInput::pickup(env)?, 0),
        ClickKind::PickupAll => (ContainerInput::pickup_all(env)?, 0),
        ClickKind::QuickMove => (ContainerInput::quick_move(env)?, 0),
        ClickKind::Swap { hotbar } => (ContainerInput::swap(env)?, hotbar),
        ClickKind::Throw => (ContainerInput::throw(env)?, 1),
    };
    let menu = click.container.unwrap_or(OWN_MENU);
    let (Ok(slot), Ok(button)) = (click.slot.try_into(), button.try_into()) else {
        return Ok(());
    };
    let game_mode = minecraft.game_mode(env)?;
    game_mode.handle_container_input(env, menu, slot, button, &input, player)?;
    Ok(())
}

/// Tells the manager about a packet that the player is about to send. Returns whether to
/// send it.
pub fn sending(env: &mut Env, packet: &Packet) -> Result<bool> {
    macro_rules! downcast {
        ($class:ty) => {{
            let packet = env.new_local_ref(packet)?;
            env.cast_local::<$class>(packet)
        }};
    }
    if let Ok(packet) = downcast!(ServerboundContainerClickPacket) {
        let Some(player) = local_player(env)? else {
            return Ok(true);
        };
        let menu = AsRef::<Player>::as_ref(&player).container_menu(env)?;
        return Ok(tell(InventoryPacket::Click {
            menu_id: packet.container_id(env)?,
            carried: carried(env, &menu)?,
        }));
    }
    if let Ok(packet) = downcast!(ServerboundContainerClosePacket) {
        let menu_id = packet.get_container_id(env)?;
        return Ok(tell(InventoryPacket::Close { menu_id }));
    }
    if let Ok(packet) = downcast!(ServerboundUseItemOnPacket) {
        if has_menu(env, &packet)? {
            tell(InventoryPacket::Interact);
        }
    } else if downcast!(ServerboundInteractPacket).is_ok() {
        tell(InventoryPacket::Interact);
    }
    Ok(true)
}

fn carried(env: &mut Env, menu: &AbstractContainerMenu) -> Result<MenuStack> {
    let carried = menu.get_carried(env)?;
    stack(env, &carried)
}

/// Whether the block opens something.
fn has_menu(env: &mut Env, packet: &ServerboundUseItemOnPacket) -> Result<bool> {
    let level = Minecraft::get_instance(env)?.level(env)?;
    if level.is_null() {
        return Ok(false);
    }
    let level: &Level = level.as_ref();
    let position = packet.hit_result(env)?.get_block_pos(env)?;
    let state = level.get_block_state(env, &position)?;
    let state: &BlockBehaviour_BlockStateBase = state.as_ref();
    let provider = state.get_menu_provider(env, level, &position)?;
    Ok(!provider.is_null())
}

/// Tells the manager about the items of a menu.
pub fn received_content(
    env: &mut Env,
    menu_id: i32,
    items: &JavaList,
    carried: &ItemStack,
) -> Result<()> {
    let stacks = (0..items.size(env)?)
        .map(|index| {
            env.with_local_frame(4, |env| {
                let item = items.get(env, index)?;
                let item = env.cast_local::<ItemStack>(item)?;
                stack(env, &item)
            })
        })
        .collect::<Result<Vec<_>>>()?;
    tell(InventoryPacket::Content {
        menu_id,
        stacks: &stacks,
        carried: stack(env, carried)?,
    });
    Ok(())
}

pub fn received_slot(env: &mut Env, menu_id: i32, slot: i32, item: &ItemStack) -> Result<()> {
    // Negative numbers are not slots of a menu.
    if let Ok(slot) = slot.try_into() {
        tell(InventoryPacket::Slot {
            menu_id,
            slot,
            stack: stack(env, item)?,
        });
    }
    Ok(())
}

pub fn received_carried(env: &mut Env, item: &ItemStack) -> Result<()> {
    tell(InventoryPacket::Carried(stack(env, item)?));
    Ok(())
}

/// Returns whether to send the packet.
pub fn tell(packet: InventoryPacket) -> bool {
    Client::get().inventory().packet(packet, Instant::now())
}
