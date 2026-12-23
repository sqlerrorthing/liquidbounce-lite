//! How far the player reaches with the Reach module.

use client::Client;
use client::modules::player::Reach;
use patchit::{Env, Result};

use crate::net::minecraft::world::item::component::AttackRange;

/// A value of the module, if it runs.
fn get(f: impl FnOnce(&Reach) -> f32) -> Option<f32> {
    let mut value = None;
    Client::get().modules().is_running_and(|reach: &Reach| {
        value = Some(f(reach));
        true
    });
    value
}

/// How much further the player reaches entities, `None` for no change.
pub fn entity_increase() -> Option<f32> {
    get(|reach| reach.entity.range_increase)
}

/// How much further the player reaches blocks, `None` for no change.
pub fn block_increase() -> Option<f32> {
    get(|reach| reach.block_range_increase)
}

/// How far the player reaches entities behind walls, if at all.
pub fn through_walls() -> Option<f32> {
    get(|reach| reach.entity.through_walls_range).filter(|range| *range > 0.0)
}

/// The range of a weapon that has its own.
pub fn attack_range<'local>(
    env: &mut Env<'local>,
    range: AttackRange<'local>,
) -> Result<AttackRange<'local>> {
    let Some(increase) = entity_increase() else {
        return Ok(range);
    };
    let min = range.min_reach(env)?.max(0.0);
    let max = range.max_reach(env)? + increase;
    let min_creative = range.min_creative_reach(env)?.max(0.0);
    let max_creative = range.max_creative_reach(env)? + increase;
    let margin = range.hitbox_margin(env)?;
    let mob_factor = range.mob_factor(env)?;
    Ok(AttackRange::new(
        env,
        min,
        max,
        min_creative,
        max_creative,
        margin,
        mob_factor,
    )?)
}
