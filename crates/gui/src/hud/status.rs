//! What is about the player, the fight and the server.

use client::hud::{HudPlayer, Picture, Scoreboard, ScoreboardElement, ScoreboardPart};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, px, relative, rgb,
};
use gpui_component::{Icon, h_flex, v_flex};

use super::{Drawing, card, rich};
use crate::theme::mix;

const SLOT: f32 = 45.0;
const ITEM: f32 = 32.0;

const HEALTH: u32 = 0x00E0_4B56;
const ABSORPTION: u32 = 0x00E3_B23C;
const ARMOR: u32 = 0x0048_90E8;
const FOOD: u32 = 0x00C2_7A3A;
const AIR: u32 = 0x0058_B9E8;

/// A bar with a number, above the hotbar.
struct Bar {
    id: &'static str,
    icon: &'static str,
    color: u32,
    value: f32,
    most: f32,
}

/// Without decimals that say nothing.
fn short(value: f32) -> String {
    let value = (value * 10.0).round() / 10.0;
    value.to_string()
}

impl Drawing<'_> {
    pub(super) fn hotbar(&self) -> Option<AnyElement> {
        let palette = self.palette;
        let player = self.state.data.player.as_ref()?;
        let data = &self.state.data;
        let has_status = matches!(player.game_mode.as_str(), "survival" | "adventure");

        // What was held last keeps showing while it fades.
        let caption = data.item_name.as_ref().map(|name| {
            card()
                .px_2()
                .py_1()
                .font_weight(FontWeight::MEDIUM)
                .child(rich(name))
        });
        let message = data
            .message
            .as_ref()
            .map(|message| div().text_center().child(rich(&message.text)));

        let slot = f32::from(player.selected_slot);
        let at = self
            .motion
            .follow("selected-slot", slot, false, self.window);
        let slots = (0..9).map(|slot| {
            div()
                .size(px(SLOT))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(self.picture(Picture::Inventory(slot), ITEM))
        });
        let slots = card().relative().flex().children(slots).child(
            div()
                .absolute()
                .top(px(-1.0))
                .left(px(-1.0) + px(SLOT) * at)
                .size(px(SLOT + 2.0))
                .rounded(px(super::RADIUS))
                .border_2()
                .border_color(palette.accent)
                .bg(palette.accent.opacity(0.14)),
        );
        let off_hand = player.off_hand.then(|| {
            card()
                .absolute()
                .bottom_0()
                .left(px(-(SLOT + 14.0)))
                .size(px(SLOT + 2.0))
                .flex()
                .items_center()
                .justify_center()
                .child(self.picture(Picture::OffHand, ITEM))
        });
        let content = v_flex()
            .relative()
            .w(px(SLOT * 9.0 + 2.0))
            .gap(px(6.0))
            .children(message.map(centered))
            .children(caption.map(centered))
            .when(has_status, |hotbar| hotbar.children(self.bars(player)))
            .child(slots)
            .children(off_hand);
        Some(content.into_any_element())
    }

    /// Health and food, with armor, absorption and air above them while there is any, and
    /// the experience below.
    #[allow(clippy::cast_precision_loss)]
    fn bars(&self, player: &HudPlayer) -> Vec<AnyElement> {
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
            player.armor as f32,
            20.0,
        );
        let absorption = bar(
            "absorption",
            "icons/heart.svg",
            ABSORPTION,
            player.absorption,
            player.max_health,
        );
        let air = bar(
            "air",
            "icons/wind.svg",
            AIR,
            // In seconds.
            (player.air / 20) as f32,
            (player.max_air / 20) as f32,
        );
        let health = bar(
            "health",
            "icons/heart.svg",
            HEALTH,
            player.health,
            player.max_health,
        );
        let food = bar(
            "food",
            "icons/drumstick.svg",
            FOOD,
            player.food as f32,
            20.0,
        );

        let pair = |left: Option<Bar>, right: Option<Bar>| {
            h_flex()
                .w_full()
                .gap(px(14.0))
                .child(div().flex_1().children(left.map(|bar| self.bar(&bar))))
                .child(div().flex_1().children(right.map(|bar| self.bar(&bar))))
                .into_any_element()
        };
        let mut rows = Vec::new();
        if absorption.value > 0.0 {
            rows.push(pair(Some(absorption), None));
        }
        let armor = (armor.value > 0.0).then_some(armor);
        let air = (player.air < player.max_air).then_some(air);
        if armor.is_some() || air.is_some() {
            rows.push(pair(armor, air));
        }
        rows.push(pair(Some(health), Some(food)));
        rows.push(self.experience(player));
        rows
    }

    fn bar(&self, bar: &Bar) -> impl IntoElement + use<> {
        let full = (bar.value / bar.most).clamp(0.0, 1.0);
        let full = self.motion.follow(bar.id, full, false, self.window);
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
                    .rounded(px(super::RADIUS - 1.0))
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
                            .text_color(self.palette.text),
                    )
                    .child(short(bar.value)),
            )
    }

    #[allow(clippy::cast_precision_loss)]
    fn experience(&self, player: &HudPlayer) -> AnyElement {
        let palette = self.palette;
        // On the way to the next level it does not go back.
        let total = player.experience_level as f32 + player.experience_progress;
        let shown = self.motion.follow("experience", total, false, self.window);
        let progress = if (total - shown).abs() < 0.001 {
            player.experience_progress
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
                    .bg(super::BACKGROUND)
                    .child(
                        div()
                            .h_full()
                            .w(relative(progress.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(palette.accent),
                    ),
            )
            .when(player.experience_level > 0, |bar| {
                bar.child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(12.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.accent)
                        .child(player.experience_level.to_string()),
                )
            })
            .into_any_element()
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn target_hud(&self) -> Option<AnyElement> {
        const FACE: f32 = 50.0;
        let palette = self.palette;
        let target = self.state.data.target.as_ref()?;
        let full = target.health / target.max_health.max(1.0);
        let full = self
            .motion
            .follow("target-health", full.clamp(0.0, 1.0), false, self.window);
        let low: Hsla = rgb(HEALTH).into();
        let health = mix(low, palette.accent, (full * 2.0).min(1.0));
        let stat = |icon: &'static str, color: Hsla, value: String| {
            h_flex()
                .gap_1()
                .text_color(palette.muted)
                .child(Icon::empty().path(icon).size(px(14.0)).text_color(color))
                .child(value)
        };
        let face = div()
            .size(px(FACE))
            .flex_none()
            .rounded(px(5.0))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.control)
            .map(|face| {
                if target.is_player && !self.is_editing {
                    face.child(self.picture(Picture::TargetFace, FACE))
                } else {
                    let first = target.name.chars().next().unwrap_or('?');
                    face.text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.faint)
                        .child(first.to_uppercase().to_string())
                }
            });
        let armor = target
            .durability
            .iter()
            .zip(0..)
            .filter_map(|(durability, slot)| {
                let left = (*durability)?.clamp(0.0, 1.0);
                let good: Hsla = rgb(0x0034_C777).into();
                Some(
                    v_flex()
                        .gap_1()
                        .items_center()
                        .child(self.picture(Picture::TargetArmor(slot), 26.0))
                        .child(
                            div()
                                .w(px(24.0))
                                .h(px(3.0))
                                .rounded_full()
                                .bg(palette.control_hover)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(left))
                                        .rounded_full()
                                        .bg(mix(low, good, left)),
                                ),
                        ),
                )
            });
        let armor: Vec<_> = armor.collect();
        let total = target.health + target.absorption;
        let content = card()
            .overflow_hidden()
            .min_w(px(220.0))
            .child(
                h_flex()
                    .px_3()
                    .py(px(10.0))
                    .gap_3()
                    .child(face)
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(target.name.clone()),
                            )
                            .child(
                                h_flex()
                                    .gap_3()
                                    .text_size(px(13.0))
                                    .child(stat("icons/heart.svg", low, short(total)))
                                    .child(stat(
                                        "icons/shield.svg",
                                        rgb(ARMOR).into(),
                                        target.armor.to_string(),
                                    )),
                            ),
                    )
                    .when(!armor.is_empty(), |target| {
                        target.child(h_flex().pl_2().gap_2().children(armor))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .h(px(5.0))
                    .bg(palette.control)
                    .child(div().h_full().w(relative(full.min(1.0))).bg(health)),
            );
        Some(content.into_any_element())
    }

    pub(super) fn effects(&self) -> Option<AnyElement> {
        let palette = self.palette;
        let effects = &self.state.data.effects;
        if effects.is_empty() {
            return None;
        }
        let rows = effects.iter().map(|effect| {
            let level = (effect.level > 1).then(|| {
                div()
                    .text_color(palette.accent)
                    .child(effect.level.to_string())
            });
            let time = effect.seconds.map_or_else(
                || "∞".to_owned(),
                |seconds| match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
                    (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
                    (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
                },
            );
            h_flex()
                .gap_2()
                .font_weight(FontWeight::MEDIUM)
                .child(self.picture(Picture::Effect(effect.id.clone()), 18.0))
                .child(effect.name.clone())
                .children(level)
                .child(div().flex_1())
                .child(
                    div()
                        .pl_2()
                        .text_size(px(12.0))
                        .text_color(palette.muted)
                        .child(time),
                )
        });
        let content = card()
            .px_2p5()
            .py_1p5()
            .whitespace_nowrap()
            .child(v_flex().gap(px(5.0)).children(rows));
        Some(content.into_any_element())
    }

    pub(super) fn scoreboard(&self, settings: &ScoreboardElement) -> Option<AnyElement> {
        let palette = self.palette;
        let Scoreboard { title, rows } = self.state.data.scoreboard.as_ref()?;
        let shows = |part: ScoreboardPart| settings.show.contains(&part);
        let header = shows(ScoreboardPart::Header).then(|| {
            h_flex()
                .justify_center()
                .px_3()
                .py_1p5()
                .bg(palette.card_hover)
                .font_weight(FontWeight::SEMIBOLD)
                .child(rich(title))
        });
        let (names, scores) = (shows(ScoreboardPart::Name), shows(ScoreboardPart::Score));
        let entries = (names || scores).then(|| {
            let rows = rows.iter().map(|(name, score)| {
                h_flex()
                    .justify_between()
                    .gap_4()
                    .min_h(px(18.0))
                    .when(names, |row| row.child(rich(name)))
                    .when(scores, |row| row.child(rich(score)))
            });
            v_flex().px_3().py_2().children(rows)
        });
        let content = card().overflow_hidden().children(header).children(entries);
        Some(content.into_any_element())
    }

    pub(super) fn keystrokes(&self) -> AnyElement {
        const KEY: f32 = 50.0;
        const GAP: f32 = 5.0;
        let palette = self.palette;
        let [forward, left, back, right, jump] = &self.state.data.keys;
        let key = |id: &str, key: &client::hud::Key, width: f32| {
            let down = self
                .motion
                .switch(&format!("key-{id}"), key.is_down, self.window);
            card()
                .w(px(width))
                .h(px(KEY))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .bg(mix(super::BACKGROUND, palette.accent.opacity(0.9), down))
                .text_color(mix(palette.text, palette.on_accent(), down))
                .font_weight(FontWeight::SEMIBOLD)
                .child(key.label.clone())
        };
        let wide = KEY * 3.0 + GAP * 2.0;
        v_flex()
            .gap(px(GAP))
            .items_center()
            .child(key("forward", forward, KEY))
            .child(
                h_flex()
                    .gap(px(GAP))
                    .child(key("left", left, KEY))
                    .child(key("back", back, KEY))
                    .child(key("right", right, KEY)),
            )
            .child(key("jump", jump, wide))
            .into_any_element()
    }
}

fn centered(content: gpui::Div) -> AnyElement {
    h_flex()
        .w_full()
        .justify_center()
        .child(content.flex_none())
        .into_any_element()
}
