use configuration::Config;
use gpui::prelude::FluentBuilder;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{h_flex, v_flex};

use crate::hud::{BACKGROUND, Component, HudContext, component};

/// The enabled modules.
#[component(at(Right = 0, Top = 0), enabled)]
pub struct ArrayList {
    /// The mode of a module next to its name.
    #[config(default = true)]
    pub show_tags: bool,
    #[config(default = Side::Right)]
    pub item_alignment: Side,
    #[config(default = Order::Descending)]
    pub order: Order,
}

impl Component for ArrayList {
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
        const SIZE: f32 = 14.0;
        const WEIGHT: FontWeight = FontWeight::MEDIUM;
        let palette = cx.palette;
        let is_left = self.item_alignment == Side::Left;
        let mut modules: Vec<_> = cx
            .state
            .modules
            .iter()
            .filter(|module| !module.hidden)
            .filter_map(|module| {
                let id = format!("list-{}", module.name);
                let shown = cx.motion.fold(&id, module.enabled, cx.window);
                (shown > 0.0).then(|| {
                    let tag = module.tag.as_ref().filter(|_| self.show_tags);
                    let tag = tag.map(|tag| format!(" {tag}"));
                    let line = format!("{}{}", module.name, tag.as_deref().unwrap_or(""));
                    let width = cx.width(&line, SIZE, WEIGHT);
                    (width, module, id, tag, shown)
                })
            })
            .collect();
        if modules.is_empty() {
            return None;
        }
        modules.sort_by(|(a, one, ..), (b, other, ..)| {
            let order = b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal);
            let order = match self.order {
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
            cx.motion.wrap(&id, shown, aligned)
        });
        let list = v_flex().children(rows.collect::<Vec<_>>());
        Some(list)
    }
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The longest at the bottom.
    Ascending,
    /// The longest at the top.
    Descending,
}
