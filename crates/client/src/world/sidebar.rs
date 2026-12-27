//! [`Sidebar`].

use bindings::java::{JavaOptional, for_each, java};
use bindings::net::minecraft::client::Minecraft;
use bindings::net::minecraft::client::player::LocalPlayer;
use bindings::net::minecraft::network::chat::numbers::StyledFormat;
use bindings::net::minecraft::world::scores::{
    DisplaySlot, Objective, PlayerScoreEntry, PlayerTeam, TeamColor,
};
use bindings::{Env, FromJava, Result};

use crate::hud::RichText;

/// How many rows the game shows.
const ROWS: usize = 15;

/// The scoreboard at the side of the screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sidebar {
    pub title: RichText,
    /// Names with their scores.
    pub rows: Vec<(RichText, RichText)>,
}

/// The one for the player's team, or else for all.
pub(super) fn sidebar(env: &mut Env, player: &LocalPlayer) -> Result<Option<Sidebar>> {
    let scoreboard = java!(env, Minecraft::get_instance().level().get_scoreboard());
    let name = player.get_scoreboard_name(env)?;
    let team = scoreboard.get_players_team(env, &name)?;
    let mut objective = Objective::null();
    if !team.is_null() {
        let color = team.get_color(env)?;
        if let Some(color) = env.cast_local::<JavaOptional>(color)?.get(env)? {
            let slot = env.cast_local::<TeamColor>(color)?.display_slot(env)?;
            objective = scoreboard.get_display_objective(env, &slot)?;
        }
    }
    if objective.is_null() {
        let everyone = DisplaySlot::sidebar(env)?;
        objective = scoreboard.get_display_objective(env, &everyone)?;
    }
    if objective.is_null() {
        return Ok(None);
    }

    let format = StyledFormat::sidebar_default(env)?;
    let format = objective.number_format_or_default(env, &format)?;
    let mut entries = Vec::new();
    let scores = scoreboard.list_player_scores_objective(env, &objective)?;
    for_each(env, scores, |env, entry| {
        let entry = env.cast_local::<PlayerScoreEntry>(entry)?;
        if !entry.is_hidden(env)? {
            let owner = entry.owner(env)?.try_to_string(env)?;
            entries.push((entry.value(env)?, owner, env.new_global_ref(&entry)?));
        }
        Ok(())
    })?;
    entries.sort_by_cached_key(|(value, owner, _)| (-i64::from(*value), owner.to_lowercase()));
    entries.truncate(ROWS);

    let title = objective.get_display_name(env)?;
    let title = RichText::from_java(env, title)?;
    let mut rows = Vec::new();
    for (_, owner, entry) in &entries {
        rows.push(env.with_local_frame(32, |env| {
            let owner = env.new_string(owner)?;
            let team = scoreboard.get_players_team(env, &owner)?;
            let name = entry.owner_name(env)?;
            let name = PlayerTeam::format_name_for_team(env, &team, &name)?;
            let name = RichText::from_java(env, name.as_ref())?;
            let score = entry.format_value(env, &format)?;
            let score = RichText::from_java(env, score.as_ref())?;
            Ok::<_, patchit::Error>((name, score))
        })?);
    }
    Ok(Some(Sidebar { title, rows }))
}
