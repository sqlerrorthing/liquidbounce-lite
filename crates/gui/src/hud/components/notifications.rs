use client::hud::{Notification, Severity};
use configuration::MultiChoice;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px, rgb};
use gpui_component::{Icon, v_flex};

use crate::hud::{Component, HudContext, card, component};
use crate::theme::mix;

/// The modules that were toggled, and other news.
#[component(at(Right = 15, Bottom = 5), enabled)]
pub struct Notifications {
    #[config(
        default = Severity::Info
            | Severity::Success
            | Severity::Error
            | Severity::Enabled
            | Severity::Disabled,
        not_empty
    )]
    pub severities: MultiChoice<Severity>,
}

impl Component for Notifications {
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        let palette = cx.palette;
        let sample = Notification::sample("Notification", "News show up here", Severity::Info);
        let samples = [(sample, true)];
        let shown = match cx.notifications {
            [] if cx.is_editing => &samples,
            shown => shown,
        };
        let cards: Vec<_> = shown
            .iter()
            .filter(|(notification, _)| self.severities.contains(notification.severity))
            .map(|(it, is_there)| {
                let id = notification(it);
                let shown = cx.motion.appear(&id, *is_there, cx.window);
                let is_on = it.severity != Severity::Disabled;
                let on = cx.motion.switch(&format!("on-{id}"), is_on, cx.window);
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
                cx.motion.wrap(&id, shown, div().pb_2().child(content))
            })
            .collect();
        // The newest is at the bottom.
        v_flex().w(px(300.0)).children(cards.into_iter().rev())
    }
}

/// The name of what moves with a notification.
pub(in crate::hud) fn notification(notification: &Notification) -> String {
    format!("notification-{}", notification.id)
}
