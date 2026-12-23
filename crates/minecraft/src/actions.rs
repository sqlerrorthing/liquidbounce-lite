//! Carries out what modules make the player do.

use client::action::{MovePacket, PlayerAction};
use client::item::Hand;
use client::{Client, Rotation};
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::game::{
    ServerboundContainerClosePacket, ServerboundMovePlayerPacket_Pos,
    ServerboundMovePlayerPacket_PosRot, ServerboundMovePlayerPacket_Rot,
    ServerboundMovePlayerPacket_StatusOnly, ServerboundSetCarriedItemPacket,
};
use crate::net::minecraft::world::effect::{MobEffectInstance, MobEffects};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::inventory::{AbstractContainerMenu, ContainerInput};
use crate::net::minecraft::world::{
    InteractionHand, InteractionResult_Success, InteractionResult_SwingSource,
};
use crate::player::{silent_slot, vec3, with_use_rotation};

/// The first slot of the hotbar in the inventory's menu.
const MENU_HOTBAR: i32 = 36;
/// Long enough to not blink.
const NIGHT_VISION_TICKS: i32 = 1337;
/// The "hotbar key" that exchanges a slot with the offhand.
const SWAP_WITH_OFFHAND: i32 = 40;

/// Does what modules have asked for since the last tick.
pub fn run(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<()> {
    for action in Client::get().actions().take() {
        // A frame for each, as there may be many.
        env.with_local_frame(32, |env| run_action(env, minecraft, player, action))?;
    }
    Ok(())
}

fn run_action(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    action: PlayerAction,
) -> Result<()> {
    match action {
        PlayerAction::SetVelocity(velocity) => {
            let velocity = vec3(env, velocity.x, velocity.y, velocity.z)?;
            let entity: &Entity = player.as_ref();
            entity.set_delta_movement_vec3(env, &velocity)?;
        }
        PlayerAction::SendMovement { packet, count } => {
            for _ in 0..count {
                let packet = move_packet(env, player, packet)?;
                send(env, player, &packet)?;
            }
        }
        PlayerAction::UseItem { hand, rotation } => {
            use_item(env, minecraft, player, hand, rotation)?;
        }
        PlayerAction::ReleaseItem => {
            AsRef::<LivingEntity>::as_ref(player).release_using_item(env)?;
        }
        PlayerAction::SetNightVision(has) => {
            let player: &LivingEntity = player.as_ref();
            let effect = MobEffects::night_vision(env)?;
            if has {
                let effect = MobEffectInstance::new_holder_int(env, &effect, NIGHT_VISION_TICKS)?;
                player.add_effect_mob_effect_instance(env, &effect)?;
            } else {
                player.remove_effect(env, &effect)?;
            }
        }
        PlayerAction::SwapHands => {
            let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
            let slot = MENU_HOTBAR + inventory.get_selected_slot(env)?;
            swap(env, minecraft, player, slot, SWAP_WITH_OFFHAND)?;
        }
        PlayerAction::SwapSlots { slot, hotbar } => {
            // The menu has the same numbers for the inventory without the hotbar.
            let (slot, hotbar) = (i32::try_from(slot), i32::try_from(hotbar));
            if let (Ok(slot @ 9..MENU_HOTBAR), Ok(hotbar)) = (slot, hotbar) {
                swap(env, minecraft, player, slot, hotbar)?;
            }
        }
        PlayerAction::CloseInventory => {
            let menu = AsRef::<Player>::as_ref(player).inventory_menu(env)?;
            let menu = AsRef::<AbstractContainerMenu>::as_ref(&menu).container_id(env)?;
            let packet = ServerboundContainerClosePacket::new_int(env, menu)?;
            let packet = env.cast_local::<Packet>(packet)?;
            send(env, player, &packet)?;
        }
    }
    Ok(())
}

/// Exchanges the item in a slot of the inventory's menu with the one in the hotbar.
fn swap(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    slot: i32,
    hotbar: i32,
) -> Result<()> {
    let player: &Player = player.as_ref();
    let menu = player.inventory_menu(env)?;
    let menu = AsRef::<AbstractContainerMenu>::as_ref(&menu).container_id(env)?;
    let input = ContainerInput::swap(env)?;
    let game_mode = minecraft.game_mode(env)?;
    game_mode.handle_container_input(env, menu, slot, hotbar, &input, player)?;
    Ok(())
}

/// Tells the server which hotbar slot the player uses.
pub fn send_slot(env: &mut Env, player: &LocalPlayer) -> Result<()> {
    let slot = match silent_slot() {
        Some(slot) => slot,
        None => {
            let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
            inventory.get_selected_slot(env)?
        }
    };
    let packet = ServerboundSetCarriedItemPacket::new_int(env, slot)?;
    let packet = env.cast_local::<Packet>(packet)?;
    send(env, player, &packet)
}

fn send(env: &mut Env, player: &LocalPlayer, packet: &Packet) -> Result<()> {
    let connection = player.connection(env)?.get_connection(env)?;
    connection.send_packet(env, packet)?;
    Ok(())
}

fn move_packet<'local>(
    env: &mut Env<'local>,
    player: &LocalPlayer,
    packet: MovePacket,
) -> Result<Packet<'local>> {
    let player: &Entity = player.as_ref();
    let (x, y, z) = (player.get_x(env)?, player.get_y(env)?, player.get_z(env)?);
    let (yaw, pitch) = (player.get_y_rot(env)?, player.get_x_rot(env)?);
    let on_ground = player.on_ground(env)?;
    let collides = player.horizontal_collision(env)?;
    Ok(match packet {
        MovePacket::OnGroundOnly => {
            let packet = ServerboundMovePlayerPacket_StatusOnly::new(env, on_ground, collides)?;
            env.cast_local::<Packet>(packet)?
        }
        MovePacket::PositionAndOnGround => {
            let packet = ServerboundMovePlayerPacket_Pos::new_double_double_double_bool_bool(
                env, x, y, z, on_ground, collides,
            )?;
            env.cast_local::<Packet>(packet)?
        }
        MovePacket::LookAndOnGround => {
            let packet =
                ServerboundMovePlayerPacket_Rot::new(env, yaw, pitch, on_ground, collides)?;
            env.cast_local::<Packet>(packet)?
        }
        MovePacket::Full => {
            let packet =
                ServerboundMovePlayerPacket_PosRot::new_double_double_double_float_float_bool_bool(
                    env, x, y, z, yaw, pitch, on_ground, collides,
                )?;
            env.cast_local::<Packet>(packet)?
        }
    })
}

/// What the game does for a click into the air, see `Minecraft.startUseItem`.
fn use_item(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    hand: Hand,
    rotation: Option<Rotation>,
) -> Result<()> {
    let hand = match hand {
        Hand::Main => InteractionHand::main_hand(env)?,
        Hand::Off => InteractionHand::off_hand(env)?,
    };
    let game_mode = minecraft.game_mode(env)?;
    let result = with_use_rotation(rotation, || game_mode.use_item(env, player, &hand))?;
    let Ok(success) = env.cast_local::<InteractionResult_Success>(result) else {
        return Ok(());
    };
    let swings = success.swing_source(env)?;
    let predicted = InteractionResult_SwingSource::predicted(env)?;
    if env.is_same_object(&swings, &predicted)? {
        let living: &LivingEntity = player.as_ref();
        let animation = living
            .get_item_in_hand(env, &hand)?
            .get_interact_animation(env)?;
        living.swing(env, &hand, &animation, false)?;
    }
    player.item_used(env, &hand)?;
    Ok(())
}
