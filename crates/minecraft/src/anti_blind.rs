//! What [`AntiBlind`] keeps the game from showing.

use client::Client;
use client::modules::render::{AntiBlind, DoRender};
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::renderer::fog::FogData;

pub fn hides(what: DoRender) -> bool {
    Client::get()
        .modules()
        .is_running_and(|anti_blind: &AntiBlind| anti_blind.hides(what))
}

pub fn cancel_if_hidden(env: &mut Env, ci: &mut CallbackInfo, what: DoRender) -> Result<()> {
    if hides(what) {
        ci.cancel(env)?;
    }
    Ok(())
}

/// Moves a fog out of sight.
pub fn clear_fog(env: &mut Env, fog: &FogData, what: DoRender) -> Result<()> {
    if hides(what) {
        fog.set_environmental_start(env, f32::MAX)?;
        fog.set_environmental_end(env, f32::MAX)?;
        fog.set_sky_end(env, f32::MAX)?;
        fog.set_cloud_end(env, f32::MAX)?;
    }
    Ok(())
}
