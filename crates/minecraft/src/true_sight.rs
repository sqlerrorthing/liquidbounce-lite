//! Draws the invisible entities that [`TrueSight`] shows.

use client::Client;
use client::modules::render::{Sight, TrueSight};
use configuration::Color;
use patchit::{Env, Result};

use crate::mixins::client::renderer::entity::state::{is_revealed, set_revealed};
use crate::net::minecraft::client::renderer::entity::state::EntityRenderState;
use crate::net::minecraft::world::entity::Entity;

/// Remembers in `state` whether to show `entity`. `EntityRenderState.isInvisible` does not
/// say it: it is reset for the layers of the entity.
pub fn track_entity(env: &mut Env, entity: &Entity, state: &EntityRenderState) -> Result<()> {
    let modules = Client::get().modules();
    if modules.is_running_and(|module: &TrueSight| module.sight.contains(Sight::Entities))
        && entity.is_invisible(env)?
    {
        set_revealed(env, state)?;
    }
    Ok(())
}

/// Whether the entity of `state` is an invisible one to show.
pub fn shows(env: &mut Env, state: &EntityRenderState) -> Result<bool> {
    is_revealed(env, state)
}

/// The tint for the entity of `state`, if it is an invisible one to show.
pub fn tint(
    env: &mut Env,
    state: &EntityRenderState,
    color: impl FnOnce(&TrueSight) -> Color,
) -> Result<Option<i32>> {
    if !shows(env, state)? {
        return Ok(None);
    }
    let color = Client::get().modules().with(color);
    Ok(color.map(|color| color.to_argb_u32().cast_signed()))
}
