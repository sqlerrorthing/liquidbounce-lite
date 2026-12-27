use client::hud::Picture;
use client::item::ArmorSlot;
use client::world::LocalPlayer;
use gpui::prelude::FluentBuilder;
use gpui::{FontWeight, Hsla, IntoElement, ParentElement, Styled, div, px, relative, rgb};
use gpui_component::{Icon, h_flex, v_flex};

use super::{ARMOR, HEALTH, short};
use crate::hud::{Component, HudContext, card, component};
use crate::theme::mix;

/// Who you fight.
#[component(at(Center = 20, CenterTranslated = 0), enabled)]
pub struct TargetHud {}

impl Component for TargetHud {
    type Data = Target;

    fn read(&self) -> Option<Target> {
        let target = LocalPlayer::get()?.target()?;
        let durability = |slot| Some(target.armor_item(slot)?.durability());
        Some(Target {
            id: target.id(),
            name: target.display_name(),
            is_player: target.is_player(),
            health: target.health(),
            max_health: target.max_health(),
            absorption: target.absorption(),
            armor: target.armor(),
            durability: ArmorSlot::ALL.map(durability),
        })
    }

    fn preview(&self) -> Option<Target> {
        Some(Target {
            id: 0,
            name: "Target".into(),
            is_player: false,
            health: 14.0,
            max_health: 20.0,
            absorption: 0.0,
            armor: 12,
            durability: [None; 4],
        })
    }

    fn render(&self, target: &Target, cx: &mut HudContext<'_>) -> impl IntoElement {
        const FACE: f32 = 50.0;
        let palette = cx.palette;
        let full = target.health / target.max_health.max(1.0);
        let full = cx
            .motion
            .follow("target-health", full.clamp(0.0, 1.0), false, cx.window);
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
                if target.is_player {
                    face.child(cx.picture(Picture::Face(target.id), FACE))
                } else {
                    let first = target.name.chars().next().unwrap_or('?');
                    face.text_size(px(24.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(palette.faint)
                        .child(first.to_uppercase().to_string())
                }
            });
        let armor =
            target
                .durability
                .iter()
                .zip(ArmorSlot::ALL)
                .filter_map(|(durability, slot)| {
                    let left = (*durability)?.clamp(0.0, 1.0);
                    let good: Hsla = rgb(0x0034_C777).into();
                    Some(
                        v_flex()
                            .gap_1()
                            .items_center()
                            .child(cx.picture(Picture::EntityArmor(target.id, slot), 26.0))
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
        card()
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
            )
    }
}

/// An entity the player fights.
#[derive(Debug, PartialEq)]
pub(crate) struct Target {
    id: i32,
    name: String,
    is_player: bool,
    health: f32,
    max_health: f32,
    absorption: f32,
    armor: u32,
    /// How much is left of its armor from the head to the feet, from 0 to 1. `None` where it
    /// wears none.
    durability: [Option<f32>; 4],
}
