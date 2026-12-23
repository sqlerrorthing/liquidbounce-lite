//! What elements show in the editor that would be empty, so that they can be arranged.

use client::hud::{
    Caption, CaptionDirection, Effect, HudState, HudTarget, Notification, Scoreboard, Severity,
};

pub(super) fn fill(state: &mut HudState) {
    let data = &mut state.data;
    if data.target.is_none() {
        data.target = Some(HudTarget {
            name: "Target".into(),
            health: 14.0,
            max_health: 20.0,
            armor: 12,
            ..HudTarget::default()
        });
    }
    if data.scoreboard.is_none() {
        let row = |name: &str, score: &str| (name.into(), score.into());
        data.scoreboard = Some(Scoreboard {
            title: "§6§lScoreboard".into(),
            rows: vec![row("Kills", "§c12"), row("Deaths", "§c3")],
        });
    }
    if data.effects.is_empty() {
        let effect = |id: &str, name: &str, level, seconds| Effect {
            id: format!("minecraft:{id}"),
            name: name.into(),
            level,
            seconds: Some(seconds),
        };
        data.effects = vec![
            effect("speed", "Speed", 2, 90),
            effect("regeneration", "Regeneration", 1, 45),
        ];
    }
    if data.captions.is_empty() {
        data.captions = vec![Caption {
            text: "Footsteps".into(),
            direction: Some(CaptionDirection::Right),
            brightness: 255,
        }];
    }
    if state.notifications.is_empty() {
        state.notifications = vec![Notification::sample(
            "Notification",
            "News show up here",
            Severity::Info,
        )];
    }
    if !state.modules.iter().any(|it| it.enabled && !it.hidden) {
        for module in state.modules.iter_mut().take(4) {
            (module.enabled, module.hidden) = (true, false);
        }
    }
}
