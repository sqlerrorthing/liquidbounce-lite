use client::hud::TabGuiState;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, px, transparent_black};
use gpui_component::{Icon, h_flex, v_flex};

use crate::hud::{Component, HudContext, card, component};
use crate::theme::{category_icon, mix};

/// The modules by category, to be toggled with the arrow keys and Enter.
#[component(at(Left = 15, Top = 90))]
pub struct TabGui {}

impl Component for TabGui {
    type Data = ();

    fn read(&self) -> Option<()> {
        Some(())
    }

    fn render(&self, (): &(), cx: &mut HudContext<'_>) -> impl IntoElement {
        let palette = cx.palette;
        let state = cx.tab_gui;
        let modules = || {
            let modules = cx.modules.iter();
            modules.filter(|module| TabGuiState::lists(module.category))
        };
        let mut categories: Vec<_> = modules().map(|module| module.category).collect();
        categories.sort_unstable();
        categories.dedup();
        let current = categories.get(state.category);

        let row = |id: String, is_selected: bool, is_on: bool| {
            let selected = cx.motion.switch(&id, is_selected, cx.window);
            let on = cx.motion.switch(&format!("on-{id}"), is_on, cx.window);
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
        let open = cx
            .motion
            .fold("tab-modules", state.module.is_some(), cx.window);
        let list = (open > 0.0).then(|| {
            let rows = modules()
                .filter(|module| Some(&module.category) == current)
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
        h_flex()
            .items_start()
            .gap_1p5()
            .text_size(px(13.0))
            .child(
                card()
                    .p_1()
                    .w(px(135.0))
                    .child(v_flex().gap(px(2.0)).children(tabs)),
            )
            .children(list)
    }
}
