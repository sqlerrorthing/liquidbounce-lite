//! What is about the client: its name, modules and news.

use client::hud::{
    ArrayList, Notification, NotificationsElement, Order, Severity, Side, TabGuiState,
};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, px, rgb, transparent_black,
};
use gpui_component::{Icon, h_flex, v_flex};
use module::keys;

use super::{BACKGROUND, Drawing, card};
use crate::theme::{category_icon, mix};

/// The name of what moves with a notification.
pub(super) fn notification(notification: &Notification) -> String {
    format!("notification-{}", notification.id)
}

impl Drawing<'_> {
    pub(super) fn watermark(&self) -> AnyElement {
        let palette = self.palette;
        h_flex()
            .gap_1p5()
            .items_end()
            .text_size(px(30.0))
            .line_height(px(36.0))
            .font_weight(FontWeight::BOLD)
            .child(
                h_flex()
                    .child(div().text_color(palette.accent).child("Liquid"))
                    .child("Bounce"),
            )
            .child(
                div()
                    .pb(px(5.0))
                    .text_size(px(12.0))
                    .line_height(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.text.opacity(0.7))
                    .child("lite"),
            )
            .into_any_element()
    }

    pub(super) fn array_list(&self, settings: &ArrayList) -> Option<AnyElement> {
        const SIZE: f32 = 14.0;
        const WEIGHT: FontWeight = FontWeight::MEDIUM;
        let palette = self.palette;
        let is_left = settings.item_alignment == Side::Left;
        let mut modules: Vec<_> = self
            .state
            .modules
            .iter()
            .filter(|module| !module.hidden)
            .filter_map(|module| {
                let id = format!("list-{}", module.name);
                let shown = self.motion.fold(&id, module.enabled, self.window);
                (shown > 0.0).then(|| {
                    let tag = module.tag.as_ref().filter(|_| settings.show_tags);
                    let tag = tag.map(|tag| format!(" {tag}"));
                    let line = format!("{}{}", module.name, tag.as_deref().unwrap_or(""));
                    let width = self.width(&line, SIZE, WEIGHT);
                    (width, module, id, tag, shown)
                })
            })
            .collect();
        if modules.is_empty() {
            return None;
        }
        modules.sort_by(|(a, one, ..), (b, other, ..)| {
            let order = b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal);
            let order = match settings.order {
                Order::Descending => order,
                Order::Ascending => order.reverse(),
            };
            order.then_with(|| one.name.cmp(other.name))
        });
        let rows = modules.into_iter().map(|(width, module, id, tag, shown)| {
            let away = (width + px(24.0)) * (1.0 - shown);
            let row = h_flex()
                .flex_none()
                .relative()
                .when(is_left, |row| {
                    row.right(away).border_l_3().rounded_r(px(4.0))
                })
                .when(!is_left, |row| {
                    row.left(away).border_r_3().rounded_l(px(4.0))
                })
                .border_color(palette.accent)
                .bg(BACKGROUND)
                .px_2()
                .py(px(4.0))
                .whitespace_nowrap()
                .text_size(px(SIZE))
                .font_weight(WEIGHT)
                .child(module.name)
                .children(tag.map(|tag| {
                    // The space is kept.
                    div()
                        .text_color(palette.muted)
                        .pl(px(4.0))
                        .child(tag.trim().to_owned())
                }));
            let aligned = h_flex()
                .when(!is_left, gpui::Styled::justify_end)
                .child(row);
            self.motion.wrap(&id, shown, aligned)
        });
        let list = v_flex().children(rows.collect::<Vec<_>>());
        Some(list.into_any_element())
    }

    pub(super) fn notifications(&self, settings: &NotificationsElement) -> Option<AnyElement> {
        let palette = self.palette;
        let cards: Vec<_> = self
            .notifications
            .iter()
            .filter(|(notification, _)| settings.severities.contains(&notification.severity))
            .map(|(it, is_there)| {
                let id = notification(it);
                let shown = self.motion.appear(&id, *is_there, self.window);
                let is_on = it.severity != Severity::Disabled;
                let on = self.motion.switch(&format!("on-{id}"), is_on, self.window);
                let good = rgb(0x0034_C777).into();
                let bad = rgb(0x00E5_4D5B).into();
                let (icon, color) = match it.severity {
                    Severity::Info => ("icons/info.svg", palette.accent),
                    Severity::Success => ("icons/circle-check.svg", good),
                    Severity::Error => ("icons/circle-alert.svg", bad),
                    Severity::Enabled | Severity::Disabled => {
                        ("icons/power.svg", mix(bad, good, on))
                    }
                };
                let content = card()
                    .flex()
                    .items_center()
                    .relative()
                    .left(px(330.0) * (1.0 - shown))
                    .w(px(300.0))
                    .gap_3()
                    .p(px(9.0))
                    .child(
                        div()
                            .flex_none()
                            .size(px(38.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(color.opacity(0.18))
                            .child(Icon::empty().path(icon).size(px(20.0)).text_color(color)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(it.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.muted)
                                    .child(it.message.clone()),
                            ),
                    );
                self.motion.wrap(&id, shown, div().pb_2().child(content))
            })
            .collect();
        // The newest is at the bottom.
        let cards = cards.into_iter().rev();
        (cards.len() > 0).then(|| v_flex().w(px(300.0)).children(cards).into_any_element())
    }

    pub(super) fn key_binds(&self) -> Option<AnyElement> {
        let palette = self.palette;
        let bound: Vec<_> = self
            .state
            .modules
            .iter()
            .filter(|module| module.bind.is_bound())
            .collect();
        if bound.is_empty() {
            return None;
        }
        let rows = bound.iter().map(|module| {
            let id = format!("bind-{}", module.name);
            let on = self.motion.switch(&id, module.enabled, self.window);
            h_flex()
                .justify_between()
                .gap_5()
                .child(
                    div()
                        .text_color(mix(palette.muted, palette.text, on))
                        .font_weight(FontWeight::MEDIUM)
                        .child(module.name),
                )
                .child(
                    div()
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .bg(mix(palette.control, palette.accent.opacity(0.25), on))
                        .text_color(mix(palette.muted, palette.accent, on))
                        .text_size(px(11.0))
                        .line_height(px(17.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(keys::name(module.bind.device, module.bind.key)),
                )
        });
        let content = card()
            .min_w(px(170.0))
            .child(self.heading("icons/keyboard.svg", "Key binds"))
            .child(
                v_flex()
                    .px_3()
                    .pt_1p5()
                    .pb_2()
                    .gap_1()
                    .text_size(px(13.0))
                    .whitespace_nowrap()
                    .children(rows),
            );
        Some(content.into_any_element())
    }

    /// The title of a card.
    fn heading(&self, icon: &'static str, title: &'static str) -> impl IntoElement + use<> {
        let palette = self.palette;
        h_flex()
            .px_3()
            .py_1p5()
            .gap_2()
            .border_b_1()
            .border_color(palette.border)
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                Icon::empty()
                    .path(icon)
                    .size(px(14.0))
                    .text_color(palette.accent),
            )
            .child(title)
    }

    pub(super) fn tab_gui(&self) -> Option<AnyElement> {
        let palette = self.palette;
        let state = &self.state.tab_gui;
        let modules = || {
            let modules = self.state.modules.iter();
            modules.filter(|module| TabGuiState::lists(module.category))
        };
        let mut categories: Vec<_> = modules().map(|module| module.category).collect();
        categories.sort_unstable();
        categories.dedup();
        let current = *categories.get(state.category)?;

        let row = |id: String, is_selected: bool, is_on: bool| {
            let selected = self.motion.switch(&id, is_selected, self.window);
            let on = self.motion.switch(&format!("on-{id}"), is_on, self.window);
            h_flex()
                .h(px(28.0))
                .px_2p5()
                .gap_2()
                .rounded(px(6.0))
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .bg(mix(transparent_black(), palette.accent, selected))
                .text_color(mix(
                    mix(palette.muted, palette.text, on),
                    palette.on_accent(),
                    selected,
                ))
        };
        let tabs = categories.iter().enumerate().map(|(index, category)| {
            row(format!("tab-{category:?}"), index == state.category, true)
                .child(Icon::empty().path(category_icon(*category)).size(px(15.0)))
                .child(category.name())
        });
        let open = self
            .motion
            .fold("tab-modules", state.module.is_some(), self.window);
        let list = (open > 0.0).then(|| {
            let rows = modules()
                .filter(|module| module.category == current)
                .enumerate()
                .map(|(index, module)| {
                    row(
                        format!("tab-module-{}", module.name),
                        state.module == Some(index),
                        module.enabled,
                    )
                    .child(module.name)
                });
            card()
                .p_1()
                .min_w(px(130.0))
                .opacity(open.min(1.0))
                .relative()
                .left(px(-10.0) * (1.0 - open))
                .child(v_flex().gap(px(2.0)).children(rows.collect::<Vec<_>>()))
        });
        let content = h_flex()
            .items_start()
            .gap_1p5()
            .text_size(px(13.0))
            .child(
                card()
                    .p_1()
                    .w(px(135.0))
                    .child(v_flex().gap(px(2.0)).children(tabs)),
            )
            .children(list);
        Some(content.into_any_element())
    }
}
