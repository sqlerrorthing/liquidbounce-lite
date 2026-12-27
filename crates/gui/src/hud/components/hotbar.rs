use client::hud::{Picture, RichText};
use client::world::{Game, LocalPlayer};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, px, relative, rgb,
};
use gpui_component::{Icon, h_flex, v_flex};

use super::{ARMOR, HEALTH, short};
use crate::hud::{BACKGROUND, Component, HudContext, RADIUS, card, component, rich};

const SLOT: f32 = 45.0;
const ITEM: f32 = 32.0;

const ABSORPTION: u32 = 0x00E3_B23C;
const FOOD: u32 = 0x00C2_7A3A;
const AIR: u32 = 0x0058_B9E8;

/// A hotbar with health, food, armor and experience in place of the game's.
#[component(at(CenterTranslated = 0, Bottom = 15))]
pub struct Hotbar {}

impl Component for Hotbar {
    type Data = Status;

    fn read(&self) -> Option<Status> {
        let player = LocalPlayer::get()?;
        Some(Status {
            has_bars: matches!(player.game_mode().as_str(), "survival" | "adventure"),
            health: player.health(),
            max_health: player.max_health(),
            absorption: player.absorption(),
            armor: player.armor(),
            food: player.food(),
            air: player.air(),
            max_air: player.max_air(),
            experience_level: player.experience_level(),
            experience_progress: player.experience_progress(),
            selected_slot: player.selected_slot(),
            off_hand: player.off_hand_item().is_some(),
            item_name: Game::item_name(),
            message: Game::overlay_message(),
        })
    }

    #[allow(clippy::cast_precision_loss)]
    fn render(&self, status: &Status, cx: &mut HudContext<'_>) -> impl IntoElement {
        let palette = cx.palette;
        let caption = status.item_name.as_ref().map(|name| {
            card()
                .px_2()
                .py_1()
                .font_weight(FontWeight::MEDIUM)
                .child(rich(name))
        });
        let message = status.message.as_ref();
        let message = message.map(|message| div().text_center().child(rich(message)));

        let slot = status.selected_slot as f32;
        let at = cx.motion.follow("selected-slot", slot, false, cx.window);
        let slots = (0..9).map(|slot| {
            div()
                .size(px(SLOT))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(cx.picture(Picture::Inventory(slot), ITEM))
        });
        let slots = card().relative().flex().children(slots).child(
            div()
                .absolute()
                .top(px(-1.0))
                .left(px(-1.0) + px(SLOT) * at)
                .size(px(SLOT + 2.0))
                .rounded(px(RADIUS))
                .border_2()
                .border_color(palette.accent)
                .bg(palette.accent.opacity(0.14)),
        );
        let off_hand = status.off_hand.then(|| {
            card()
                .absolute()
                .bottom_0()
                .left(px(-(SLOT + 14.0)))
                .size(px(SLOT + 2.0))
                .flex()
                .items_center()
                .justify_center()
                .child(cx.picture(Picture::OffHand, ITEM))
        });
        v_flex()
            .relative()
            .w(px(SLOT * 9.0 + 2.0))
            .gap(px(6.0))
            .children(message.map(centered))
            .children(caption.map(centered))
            .when(status.has_bars, |hotbar| hotbar.children(bars(cx, status)))
            .child(slots)
            .children(off_hand)
    }
}

/// How the player is.
#[derive(Debug, PartialEq)]
pub(crate) struct Status {
    /// Whether the game shows health and the like, as it does unless in creative mode.
    has_bars: bool,
    health: f32,
    max_health: f32,
    absorption: f32,
    armor: u32,
    food: u32,
    air: u32,
    max_air: u32,
    experience_level: u32,
    experience_progress: f32,
    selected_slot: usize,
    off_hand: bool,
    item_name: Option<RichText>,
    message: Option<RichText>,
}

/// A bar with a number, above the hotbar.
struct Bar {
    id: &'static str,
    icon: &'static str,
    color: u32,
    value: f32,
    most: f32,
}

/// Health and food, with armor, absorption and air above them while there is any, and
/// the experience below.
#[allow(clippy::cast_precision_loss)]
fn bars(cx: &HudContext<'_>, status: &Status) -> Vec<AnyElement> {
    let bar = |id, icon, color, value, most: f32| Bar {
        id,
        icon,
        color,
        value,
        most: most.max(1.0),
    };
    let armor = bar(
        "armor",
        "icons/shield.svg",
        ARMOR,
        status.armor as f32,
        20.0,
    );
    let absorption = bar(
        "absorption",
        "icons/heart.svg",
        ABSORPTION,
        status.absorption,
        status.max_health,
    );
    let air = bar(
        "air",
        "icons/wind.svg",
        AIR,
        // In seconds.
        (status.air / 20) as f32,
        (status.max_air / 20) as f32,
    );
    let health = bar(
        "health",
        "icons/heart.svg",
        HEALTH,
        status.health,
        status.max_health,
    );
    let food = bar(
        "food",
        "icons/drumstick.svg",
        FOOD,
        status.food as f32,
        20.0,
    );

    let pair = |left: Option<Bar>, right: Option<Bar>| {
        h_flex()
            .w_full()
            .gap(px(14.0))
            .child(div().flex_1().children(left.map(|bar| draw_bar(cx, &bar))))
            .child(div().flex_1().children(right.map(|bar| draw_bar(cx, &bar))))
            .into_any_element()
    };
    let mut rows = Vec::new();
    if absorption.value > 0.0 {
        rows.push(pair(Some(absorption), None));
    }
    let armor = (armor.value > 0.0).then_some(armor);
    let air = (status.air < status.max_air).then_some(air);
    if armor.is_some() || air.is_some() {
        rows.push(pair(armor, air));
    }
    rows.push(pair(Some(health), Some(food)));
    rows.push(experience(cx, status));
    rows
}

fn draw_bar(cx: &HudContext<'_>, bar: &Bar) -> impl IntoElement + use<> {
    let full = (bar.value / bar.most).clamp(0.0, 1.0);
    let full = cx.motion.follow(bar.id, full, false, cx.window);
    let color: Hsla = rgb(bar.color).into();
    card()
        .relative()
        .h(px(22.0))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(relative(full.clamp(0.0, 1.0)))
                .rounded(px(RADIUS - 1.0))
                .bg(color.opacity(0.85)),
        )
        .child(
            h_flex()
                .absolute()
                .size_full()
                .px(px(7.0))
                .justify_between()
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    Icon::empty()
                        .path(bar.icon)
                        .size(px(13.0))
                        .text_color(cx.palette.text),
                )
                .child(short(bar.value)),
        )
}

#[allow(clippy::cast_precision_loss)]
fn experience(cx: &HudContext<'_>, status: &Status) -> AnyElement {
    let palette = cx.palette;
    // On the way to the next level it does not go back.
    let total = status.experience_level as f32 + status.experience_progress;
    let shown = cx.motion.follow("experience", total, false, cx.window);
    let progress = if (total - shown).abs() < 0.001 {
        status.experience_progress
    } else {
        shown.fract()
    };
    h_flex()
        .w_full()
        .gap_2()
        .child(
            div()
                .flex_1()
                .h(px(5.0))
                .rounded_full()
                .bg(BACKGROUND)
                .child(
                    div()
                        .h_full()
                        .w(relative(progress.clamp(0.0, 1.0)))
                        .rounded_full()
                        .bg(palette.accent),
                ),
        )
        .when(status.experience_level > 0, |bar| {
            bar.child(
                div()
                    .text_size(px(12.0))
                    .line_height(px(12.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.accent)
                    .child(status.experience_level.to_string()),
            )
        })
        .into_any_element()
}

fn centered(content: gpui::Div) -> AnyElement {
    h_flex()
        .w_full()
        .justify_center()
        .child(content.flex_none())
        .into_any_element()
}
