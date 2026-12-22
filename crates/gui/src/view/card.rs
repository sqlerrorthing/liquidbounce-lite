//! A module: its name, bind and switch, and its settings when unfolded.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px, radians,
};
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::{Bind, BindAction, keys};

use super::ClickGui;
use crate::model::ModuleState;

impl ClickGui {
    pub(super) fn card(&self, state: &ModuleState, cx: &mut Context<Self>) -> AnyElement {
        let palette = self.palette;
        let module = &state.module;
        let info = module.info();
        let name = module.name();
        let id = |part: &str| SharedString::from(format!("{part}-{name}"));
        let expanded = self.expanded.contains(name);
        let can_expand = state.has_settings() || !info.not_activatable;

        let header = h_flex()
            .id(id("header"))
            .min_h(px(58.0))
            .px_4()
            .py_2p5()
            .gap_3()
            .cursor_pointer()
            // As in other click GUIs: left toggles, right unfolds.
            .on_click({
                let module = module.clone();
                cx.listener(move |gui, _, _, _| gui.toggle(&module))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |gui, _, window, cx| {
                    if can_expand {
                        gui.expand(name, window, cx);
                    }
                }),
            )
            .child(
                div()
                    .w(px(3.0))
                    .h(px(26.0))
                    .rounded_full()
                    .bg(if state.enabled {
                        palette.accent
                    } else {
                        palette.control
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .when(!state.enabled && !info.not_activatable, |name| {
                                name.text_color(palette.text.opacity(0.75))
                            })
                            .child(name),
                    )
                    .children(info.description.map(|description| {
                        div()
                            .text_size(px(12.0))
                            .text_color(palette.muted)
                            .truncate()
                            .child(description)
                    })),
            )
            .when(!info.not_activatable, |header| {
                let module = module.clone();
                header.child(self.bind_button(state, cx)).child(
                    // A click on the switch is not one on the header.
                    div()
                        .id(id("switch-area"))
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            Switch::new(id("switch"))
                                .small()
                                .checked(state.enabled)
                                .on_change(cx.listener(move |gui, _, _, cx| {
                                    cx.stop_propagation();
                                    gui.toggle(&module);
                                })),
                        ),
                )
            })
            .when(can_expand, |header| {
                header.child(
                    div()
                        .id(id("expand"))
                        .size(px(26.0))
                        .rounded(px(7.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(palette.muted)
                        .hover(|button| button.bg(palette.control_hover))
                        .on_click(cx.listener(move |gui, _, window, cx| {
                            cx.stop_propagation();
                            gui.expand(name, window, cx);
                        }))
                        .child(
                            Icon::empty()
                                .path("icons/chevron-down.svg")
                                .size(px(16.0))
                                .when(expanded, |icon| icon.rotate(radians(std::f32::consts::PI))),
                        ),
                )
            });

        v_flex()
            .id(id("card"))
            .flex_none()
            .rounded(px(10.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.card)
            .hover(|card| card.bg(palette.card_hover))
            .child(header)
            .when(expanded, |card| {
                card.child(
                    v_flex()
                        .mx_4()
                        .pt_1()
                        .pb_3()
                        .border_t_1()
                        .border_color(palette.border)
                        .children(self.settings(&state.module, "", &state.settings, cx))
                        .when(state.bind.is_bound(), |settings| {
                            settings.child(self.bind_action(state, cx))
                        })
                        .when(
                            !state.has_settings() && !state.bind.is_bound(),
                            |settings| {
                                settings.child(
                                    div()
                                        .pt_2()
                                        .text_size(px(12.0))
                                        .text_color(palette.faint)
                                        .child("No settings"),
                                )
                            },
                        ),
                )
            })
            .into_any_element()
    }

    fn bind_button(&self, state: &ModuleState, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let name = state.module.name();
        let capturing = self.capturing == Some(name);
        let label = if capturing {
            "Press a key".into()
        } else if state.bind.is_bound() {
            keys::name(state.bind.device, state.bind.key)
        } else {
            String::new()
        };
        h_flex()
            .id(SharedString::from(format!("bind-{name}")))
            .h(px(26.0))
            .px_2()
            .gap_1p5()
            .rounded(px(7.0))
            .border_1()
            .border_color(if capturing {
                palette.accent
            } else {
                palette.border
            })
            .bg(palette.control)
            .hover(|button| button.bg(palette.control_hover))
            .text_size(px(12.0))
            .text_color(if capturing {
                palette.text
            } else {
                palette.muted
            })
            .on_click(cx.listener(move |gui, _, _, cx| {
                cx.stop_propagation();
                gui.capture((!capturing).then_some(name));
                cx.notify();
            }))
            .child(Icon::empty().path("icons/keyboard.svg").size(px(14.0)))
            .when(!label.is_empty(), |button| button.child(label))
    }

    fn bind_action(&self, state: &ModuleState, cx: &mut Context<Self>) -> AnyElement {
        const ACTIONS: [(BindAction, &str); 3] = [
            (BindAction::Toggle, "Toggle"),
            (BindAction::Hold, "Hold"),
            (BindAction::Smart, "Smart"),
        ];
        let bind = state.bind;
        let module = &state.module;
        let options = ACTIONS.map(|(action, label)| {
            let module = module.clone();
            self.option(
                format!("bind-action-{}-{label}", module.name()),
                label.into(),
                bind.action == action,
            )
            .on_click(cx.listener(move |gui, _, _, _| {
                let module = module.clone();
                let bind = Bind { action, ..bind };
                gui.actions.push(move || module.set_bind(bind));
            }))
        });
        self.row(
            "Bind",
            Some(match bind.action {
                BindAction::Toggle => "The key toggles the module.",
                BindAction::Hold => "Enabled while the key is held.",
                BindAction::Smart => "A tap toggles, holding enables until the key is released.",
            }),
            self.options(options),
        )
    }
}
