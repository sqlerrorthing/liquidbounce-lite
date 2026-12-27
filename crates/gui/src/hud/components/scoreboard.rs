use client::world::{LocalPlayer, Sidebar};
use configuration::{Config, MultiChoice};
use gpui::prelude::FluentBuilder;
use gpui::{FontWeight, IntoElement, ParentElement, Styled, px};
use gpui_component::{h_flex, v_flex};

use crate::hud::{Component, HudContext, card, component, rich};

/// The server's scoreboard.
#[component(at(Left = 15, CenterTranslated = 0), enabled)]
pub struct Scoreboard {
    #[config(default = ScoreboardPart::Header | ScoreboardPart::Name | ScoreboardPart::Score, not_empty)]
    pub show: MultiChoice<ScoreboardPart>,
}

impl Component for Scoreboard {
    type Data = Sidebar;

    fn read(&self) -> Option<Sidebar> {
        LocalPlayer::get()?.sidebar()
    }

    fn preview(&self) -> Option<Sidebar> {
        Some(Sidebar {
            title: "§6§lScoreboard".into(),
            rows: vec![
                ("Kills".into(), "§c12".into()),
                ("Deaths".into(), "§c3".into()),
            ],
        })
    }

    fn render(
        &self,
        Sidebar { title, rows }: &Sidebar,
        cx: &mut HudContext<'_>,
    ) -> impl IntoElement {
        let palette = cx.palette;
        let shows = |part: ScoreboardPart| self.show.contains(part);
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
        card().overflow_hidden().children(header).children(entries)
    }
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreboardPart {
    Header,
    Name,
    Score,
}
