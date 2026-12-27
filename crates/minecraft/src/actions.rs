//! Carries out what modules make the player do.

use bindings::IntoJava;
use client::action::{MovePacket, PlayerAction};
use client::{Client, Rotation};
use patchit::{Env, Result};

use crate::interaction;
use crate::java::java;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::{BlockPos, Direction, Holder};
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::protocol::game::{
    ServerboundContainerClosePacket, ServerboundMovePlayerPacket_Pos,
    ServerboundMovePlayerPacket_PosRot, ServerboundMovePlayerPacket_Rot,
    ServerboundMovePlayerPacket_StatusOnly, ServerboundPlayerActionPacket,
    ServerboundPlayerActionPacket_Action, ServerboundSetCarriedItemPacket,
};
use crate::net::minecraft::sounds::{SoundEvent, SoundEvents};
use crate::net::minecraft::world::effect::{MobEffectInstance, MobEffects};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::inventory::{AbstractContainerMenu, ContainerInput};
use crate::player::silent_slot;

const HOTBAR_SLOTS: i32 = 9;
/// The id of the menu of the player's own inventory.
const INVENTORY_MENU: i32 = 0;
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
            let velocity = velocity.into_java(env)?;
            let entity: &Entity = player.as_ref();
            entity.set_delta_movement_vec3(env, &velocity)?;
        }
        PlayerAction::SendMovement { packet, count } => {
            let own: &Entity = player.as_ref();
            let rotation = Rotation::new(own.get_y_rot(env)?, own.get_x_rot(env)?);
            for _ in 0..count {
                let packet = move_packet(env, player, packet, rotation)?;
                send(env, player, packet)?;
            }
        }
        PlayerAction::UseItem { hand, rotation } => {
            interaction::use_item(env, minecraft, player, hand, rotation)?;
        }
        PlayerAction::ReleaseItem => {
            AsRef::<LivingEntity>::as_ref(player).release_using_item(env)?;
        }
        PlayerAction::StopUsingItem => {
            let game_mode = minecraft.game_mode(env)?;
            game_mode.release_using_item(env, player)?;
        }
        PlayerAction::Block(block) => interaction::block(env, minecraft, player, block)?,
        PlayerAction::Attack {
            entity,
            keep_sprint,
        } => interaction::attack(env, minecraft, player, entity, keep_sprint)?,
        PlayerAction::Miss => interaction::miss(env, minecraft, player)?,
        PlayerAction::SendRotation(rotation) => {
            // Servers disconnect players that send a second position in the same tick.
            let packet = move_packet(env, player, MovePacket::LookAndOnGround, rotation)?;
            send(env, player, packet)?;
        }
        PlayerAction::SendCloseInventory => {
            let packet = ServerboundContainerClosePacket::new_int(env, INVENTORY_MENU)?;
            send(env, player, packet)?;
        }
        PlayerAction::SwitchSlotAndBack => {
            let slot = java!(
                env,
                player.to::<Player>().get_inventory().get_selected_slot()
            );
            for slot in [(slot + 1) % HOTBAR_SLOTS, slot] {
                let packet = ServerboundSetCarriedItemPacket::new_int(env, slot)?;
                send(env, player, packet)?;
            }
        }
        PlayerAction::SwapHandsAndBack => {
            for _ in 0..2 {
                let action = ServerboundPlayerActionPacket_Action::swap_item_with_offhand(env)?;
                let (position, side) = (BlockPos::zero(env)?, Direction::down(env)?);
                let packet = ServerboundPlayerActionPacket::new_action_block_pos_direction(
                    env, &action, &position, &side,
                )?;
                send(env, player, packet)?;
            }
        }
        PlayerAction::PlayClick { volume, pitch } => play_click(env, player, volume, pitch)?,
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
            let slot = java!(
                env,
                player.to::<Player>().get_inventory().get_selected_slot()
            );
            let slot = MENU_HOTBAR + slot;
            swap(env, minecraft, player, slot, SWAP_WITH_OFFHAND)?;
        }
    }
    Ok(())
}

/// Plays the sound of a button where the player is.
fn play_click(env: &mut Env, player: &LocalPlayer, volume: f32, pitch: f32) -> Result<()> {
    let sound = java!(
        env,
        SoundEvents::ui_button_click()
            .to::<Holder>()
            .value()
            .to::<SoundEvent>()
    );
    let own: &Entity = player.as_ref();
    let category = own.get_sound_source(env)?;
    let (x, y, z) = (own.get_x(env)?, own.get_y(env)?, own.get_z(env)?);
    let level = own.level(env)?;
    level.play_sound_entity_double_double_double_sound_event_sound_source_float_float(
        env, player, x, y, z, &sound, &category, volume, pitch,
    )?;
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
    let menu = java!(
        env,
        player
            .inventory_menu()
            .to::<AbstractContainerMenu>()
            .container_id()
    );
    let input = ContainerInput::swap(env)?;
    let game_mode = minecraft.game_mode(env)?;
    game_mode.handle_container_input(env, menu, slot, hotbar, &input, player)?;
    Ok(())
}

/// Tells the server which hotbar slot the player uses.
pub fn send_slot(env: &mut Env, player: &LocalPlayer) -> Result<()> {
    let slot = match silent_slot() {
        Some(slot) => slot,
        None => java!(
            env,
            player.to::<Player>().get_inventory().get_selected_slot()
        ),
    };
    let packet = ServerboundSetCarriedItemPacket::new_int(env, slot)?;
    send(env, player, packet)
}

/// Sends a packet to the server.
pub fn send<'packet>(
    env: &mut Env,
    player: &LocalPlayer,
    packet: impl AsRef<Packet<'packet>>,
) -> Result<()> {
    let connection = player.connection(env)?.get_connection(env)?;
    connection.send_packet(env, packet)?;
    Ok(())
}

fn move_packet<'local>(
    env: &mut Env<'local>,
    player: &LocalPlayer,
    packet: MovePacket,
    rotation: Rotation,
) -> Result<Packet<'local>> {
    let player: &Entity = player.as_ref();
    let (x, y, z) = (player.get_x(env)?, player.get_y(env)?, player.get_z(env)?);
    let Rotation { yaw, pitch } = rotation;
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
