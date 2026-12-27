//! Reads the game for the HUD.

use std::cell::RefCell;
use std::collections::BTreeMap;

use client::DVec3;
use client::hud::{
    Caption, CaptionDirection, Effect, Elements, HudData, HudPlayer, HudTarget, Key,
    OverlayMessage, RichText, Scoreboard, Span,
};
use client::world::player_view;
use gui::components;
use patchit::prelude::*;
use patchit::{Env, Result};

use super::armor_slot;
use crate::java::{JavaList, JavaOptional, for_each};
use crate::net::minecraft::client::gui::screens::inventory::{
    AbstractContainerScreen, ContainerScreen,
};
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::client::{KeyMapping, Minecraft};
use crate::net::minecraft::core::registries::BuiltInRegistries;
use crate::net::minecraft::network::chat::Component;
use crate::net::minecraft::network::chat::contents::TranslatableContents;
use crate::net::minecraft::network::chat::numbers::StyledFormat;
use crate::net::minecraft::world::effect::MobEffectInstance;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::inventory::{AbstractContainerMenu, Slot};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::level::Level;
use crate::net::minecraft::world::scores::{DisplaySlot, Objective, PlayerScoreEntry, TeamColor};
use crate::player::{local_player, selected_slot};
use crate::status::unsigned;

/// How many slots the player has: the inventory, the armor and the off hand.
const SLOTS: i32 = 41;
/// How many rows of a scoreboard show.
const ROWS: usize = 15;

thread_local! {
    /// What the game would have drawn as its subtitles.
    static CAPTIONS: RefCell<Vec<Caption>> = const { RefCell::new(Vec::new()) };
}

/// Only reads what the `elements` need, or could need once the user adds others.
pub(super) fn read(
    env: &mut Env,
    minecraft: &Minecraft,
    elements: &Elements,
    target: Option<&LivingEntity>,
) -> Result<HudData> {
    let Some(player) = local_player(env)? else {
        return Ok(HudData::default());
    };
    let mut data = HudData {
        player: Some(read_player(env, minecraft, &player)?),
        ..HudData::default()
    };
    if let Some(target) = target
        && elements.shows::<components::TargetHud>()
        && target.is_alive(env)?
    {
        data.target = Some(read_target(env, target)?);
    }
    if elements.shows::<components::Effects>() {
        data.effects = read_effects(env, player.as_ref())?;
    }
    if elements.shows::<components::Scoreboard>() {
        data.scoreboard = read_scoreboard(env, minecraft, &player)?;
    }
    if elements.shows::<components::Keystrokes>() {
        data.keys = read_keys(env, minecraft)?;
    }
    if elements.shows::<components::InventoryStatistics>() {
        data.items = count_items(env, &player)?;
    }
    if elements.shows::<components::Hotbar>() {
        let hud = minecraft.gui(env)?.hud(env)?;
        if hud.tool_highlight_timer(env)? > 0 {
            let stack = hud.last_tool_highlight(env)?;
            if !stack.is_empty(env)? {
                let name = stack.get_styled_hover_name(env)?;
                data.item_name = Some(rich(env, &name)?);
            }
        }
        if hud.overlay_message_time(env)? > 0 {
            let message = hud.overlay_message_string(env)?;
            if !message.is_null() {
                let text = rich(env, &message)?;
                data.message = Some(OverlayMessage { text });
            }
        }
    }
    if elements.shows::<components::ClosedCaptions>() {
        data.captions = CAPTIONS.with_borrow(Clone::clone);
    }
    Ok(data)
}

fn read_player(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<HudPlayer> {
    let entity: &Entity = player.as_ref();
    let living: &LivingEntity = player.as_ref();
    let human: &Player = player.as_ref();
    let name = human.get_scoreboard_name(env)?;
    let position = entity.position(env)?;
    let velocity = entity.get_delta_movement(env)?;
    let dimension = AsRef::<Level>::as_ref(&minecraft.level(env)?).dimension(env)?;
    let mode = minecraft.game_mode(env)?.get_player_mode(env)?;
    let info = minecraft
        .get_connection(env)?
        .get_player_info_string(env, &name)?;
    let off_hand = living.get_offhand_item(env)?;
    Ok(HudPlayer {
        name: name.try_to_string(env)?,
        dimension: dimension.identifier(env)?.to_string(env)?.to_string(),
        position: DVec3::new(position.x(env)?, position.y(env)?, position.z(env)?),
        velocity: DVec3::new(velocity.x(env)?, velocity.y(env)?, velocity.z(env)?),
        rotation: player_view(env, player)?.rotation,
        game_mode: mode.get_name(env)?.try_to_string(env)?,
        health: living.get_health(env)?,
        max_health: living.get_max_health(env)?,
        absorption: living.get_absorption_amount(env)?,
        armor: unsigned(living.get_armor_value(env)?),
        food: unsigned(human.get_food_data(env)?.get_food_level(env)?),
        air: unsigned(entity.get_air_supply(env)?),
        max_air: unsigned(entity.get_max_air_supply(env)?),
        experience_level: unsigned(human.experience_level(env)?),
        experience_progress: human.experience_progress(env)?,
        selected_slot: selected_slot(env, player)?.try_into().unwrap_or(0),
        off_hand: !off_hand.is_empty(env)?,
        // It is missing for a moment after joining.
        ping: if info.is_null() {
            0
        } else {
            unsigned(info.get_latency(env)?)
        },
        fps: unsigned(minecraft.get_fps(env)?),
    })
}

#[allow(clippy::cast_precision_loss)]
fn read_target(env: &mut Env, target: &LivingEntity) -> Result<HudTarget> {
    let entity: &Entity = target.as_ref();
    let mut durability = [None; 4];
    for (slot, durability) in (0..).zip(&mut durability) {
        let slot = armor_slot(env, slot)?;
        let stack = target.get_item_by_slot(env, &slot)?;
        if !stack.is_empty(env)? {
            let most = stack.get_max_damage(env)?;
            let left = most - stack.get_damage_value(env)?;
            *durability = Some(if most > 0 {
                left as f32 / most as f32
            } else {
                1.0
            });
        }
    }
    let name = entity.get_name(env)?.get_string(env)?;
    Ok(HudTarget {
        name: name.try_to_string(env)?,
        is_player: env.as_cast::<Player>(entity).is_ok(),
        health: target.get_health(env)?,
        max_health: target.get_max_health(env)?,
        absorption: target.get_absorption_amount(env)?,
        armor: unsigned(target.get_armor_value(env)?),
        durability,
    })
}

fn read_effects(env: &mut Env, player: &LivingEntity) -> Result<Vec<Effect>> {
    let effects = player.get_active_effects(env)?;
    let mut read = Vec::new();
    for_each(env, effects, |env, effect| {
        let effect = env.cast_local::<MobEffectInstance>(effect)?;
        let kind = effect.get_effect(env)?;
        let id = kind.get_registered_name(env)?.try_to_string(env)?;
        let key = effect.get_description_id(env)?;
        let name = Component::translatable_string(env, &key)?;
        let name = AsRef::<Component>::as_ref(&name).get_string(env)?;
        read.push(Effect {
            id,
            name: name.try_to_string(env)?,
            level: unsigned(effect.get_amplifier(env)?) + 1,
            seconds: if effect.is_infinite_duration(env)? {
                None
            } else {
                Some(unsigned(effect.get_duration(env)?) / 20)
            },
        });
        Ok(())
    })?;
    // The game keeps them in no particular order.
    read.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(read)
}

/// What the game would show at the side, for the player's team or else for all.
fn read_scoreboard(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
) -> Result<Option<Scoreboard>> {
    let level = minecraft.level(env)?;
    let scoreboard = level.get_scoreboard(env)?;
    let name = AsRef::<Player>::as_ref(player).get_scoreboard_name(env)?;
    let team = scoreboard.get_players_team(env, &name)?;
    let mut objective = Objective::null();
    if !team.is_null() {
        let color = team.get_color(env)?;
        if let Some(color) = env.cast_local::<JavaOptional>(color)?.get(env)? {
            let slot = env.cast_local::<TeamColor>(color)?.display_slot(env)?;
            objective = scoreboard.get_display_objective(env, &slot)?;
        }
    }
    if objective.is_null() {
        let sidebar = DisplaySlot::sidebar(env)?;
        objective = scoreboard.get_display_objective(env, &sidebar)?;
    }
    if objective.is_null() {
        return Ok(None);
    }

    let format = StyledFormat::sidebar_default(env)?;
    let format = objective.number_format_or_default(env, &format)?;
    let mut entries = Vec::new();
    let scores = scoreboard.list_player_scores_objective(env, &objective)?;
    for_each(env, scores, |env, entry| {
        let entry = env.cast_local::<PlayerScoreEntry>(entry)?;
        if !entry.is_hidden(env)? {
            let owner = entry.owner(env)?.try_to_string(env)?;
            entries.push((entry.value(env)?, owner, env.new_global_ref(&entry)?));
        }
        Ok(())
    })?;
    entries.sort_by_cached_key(|(value, owner, _)| (-i64::from(*value), owner.to_lowercase()));
    entries.truncate(ROWS);

    let title = objective.get_display_name(env)?;
    let title = rich(env, &title)?;
    let mut rows = Vec::new();
    for (_, owner, entry) in &entries {
        rows.push(env.with_local_frame(32, |env| {
            let owner = env.new_string(owner)?;
            let team = scoreboard.get_players_team(env, &owner)?;
            let name = entry.owner_name(env)?;
            let name = crate::net::minecraft::world::scores::PlayerTeam::format_name_for_team(
                env, &team, &name,
            )?;
            let score = entry.format_value(env, &format)?;
            Ok::<_, patchit::Error>((rich(env, name.as_ref())?, rich(env, score.as_ref())?))
        })?);
    }
    Ok(Some(Scoreboard { title, rows }))
}

fn read_keys(env: &mut Env, minecraft: &Minecraft) -> Result<[Key; 5]> {
    let options = minecraft.options(env)?;
    let keys: [KeyMapping; 5] = [
        options.key_up(env)?,
        options.key_left(env)?,
        options.key_down(env)?,
        options.key_right(env)?,
        options.key_jump(env)?,
    ];
    let mut read: [Key; 5] = Default::default();
    for (key, read) in keys.iter().zip(&mut read) {
        let label = key.get_translated_key_message(env)?.get_string(env)?;
        *read = Key {
            label: label.try_to_string(env)?,
            is_down: key.is_down(env)?,
        };
    }
    Ok(read)
}

fn count_items(env: &mut Env, player: &LocalPlayer) -> Result<BTreeMap<String, u32>> {
    let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
    let items = BuiltInRegistries::item(env)?;
    let mut counts = BTreeMap::new();
    for slot in 0..SLOTS {
        env.with_local_frame(16, |env| {
            let stack = inventory.get_item(env, slot)?;
            if !stack.is_empty(env)? {
                let item = stack.get_item(env)?;
                let id = items.get_key(env, item)?.to_string(env)?.to_string();
                *counts.entry(id).or_default() += unsigned(stack.get_count(env)?);
            }
            Ok::<_, patchit::Error>(())
        })?;
    }
    Ok(counts)
}

/// Copies of what is in the ender chest, if it is open.
pub(super) fn open_ender_chest(
    env: &mut Env,
    minecraft: &Minecraft,
) -> Result<Option<Vec<Global<ItemStack<'static>>>>> {
    const SIZE: i32 = 27;
    let screen = minecraft.gui(env)?.screen(env)?;
    if screen.is_null() {
        return Ok(None);
    }
    let title = screen.get_title(env)?.get_contents(env)?;
    let Ok(title) = env.cast_local::<TranslatableContents>(title) else {
        return Ok(None);
    };
    if title.get_key(env)?.try_to_string(env)? != "container.enderchest" {
        return Ok(None);
    }
    let Ok(screen) = env.cast_local::<ContainerScreen>(screen) else {
        return Ok(None);
    };
    let menu = AsRef::<AbstractContainerScreen>::as_ref(&screen).get_menu(env)?;
    let slots = env.cast_local::<AbstractContainerMenu>(menu)?.slots(env)?;
    let slots = env.cast_local::<JavaList>(slots)?;
    let mut stacks = Vec::new();
    for index in 0..SIZE.min(slots.size(env)?) {
        stacks.push(env.with_local_frame(16, |env| {
            let slot = slots.get(env, index)?;
            let stack = env.cast_local::<Slot>(slot)?.get_item(env)?.copy(env)?;
            Ok::<_, patchit::Error>(env.new_global_ref(&stack)?)
        })?);
    }
    Ok(Some(stacks))
}

/// The game starts to draw its subtitles.
pub(crate) fn clear_captions() {
    CAPTIONS.with_borrow_mut(Vec::clear);
}

/// It would draw an arrow, and next to it the text that comes next.
pub(crate) fn caption_arrow(direction: CaptionDirection) {
    CAPTIONS.with_borrow_mut(|captions| {
        captions.push(Caption {
            text: RichText::default(),
            direction: Some(direction),
            brightness: 0,
        });
    });
}

pub(crate) fn caption_text(env: &mut Env, text: &Component, color: i32) -> Result<()> {
    let text = rich(env, text)?;
    // It is gray.
    let [.., brightness] = color.to_be_bytes();
    CAPTIONS.with_borrow_mut(|captions| {
        let direction = captions
            .pop_if(|caption| caption.text.is_empty())
            .and_then(|caption| caption.direction);
        captions.push(Caption {
            text,
            direction,
            brightness,
        });
    });
    Ok(())
}

/// The text with its styles.
pub(super) fn rich(env: &mut Env, text: &Component) -> Result<RichText> {
    env.with_local_frame(32, |env| {
        let parts = text.to_flat_list(env)?;
        let mut rich = RichText::default();
        for_each(env, parts, |env, part| {
            let part = env.cast_local::<Component>(part)?;
            let style = part.get_style(env)?;
            let color = style.get_color(env)?;
            let color = if color.is_null() {
                None
            } else {
                let [_, r, g, b] = color.get_value(env)?.to_be_bytes();
                Some(configuration::Color::rgb(r, g, b))
            };
            rich.push(Span {
                text: part.get_string(env)?.try_to_string(env)?,
                color,
                bold: style.is_bold(env)?,
                underlined: style.is_underlined(env)?,
                strikethrough: style.is_strikethrough(env)?,
            });
            Ok(())
        })?;
        Ok(rich)
    })
}
