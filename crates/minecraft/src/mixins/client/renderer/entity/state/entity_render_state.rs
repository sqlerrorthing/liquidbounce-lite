use patchit::prelude::*;
use patchit::unique::{self, UniqueSpec};
use patchit::{Env, Result};

use crate::net::minecraft::client::renderer::entity::state::EntityRenderState;

#[mixin(target = EntityRenderState)]
pub struct EntityRenderStateMixin {
    /// Whether `Chams` shows the entity.
    #[unique(default = false, name = "liquidbounce$chams", public)]
    chams: bool,
}

#[mixin_impl]
impl EntityRenderStateMixin {}

/// The field above, for the code that has a state and not the mixin.
const CHAMS: UniqueSpec = UniqueSpec {
    name: "liquidbounce$chams",
    desc: "Z",
    is_static: false,
};

pub fn is_chams_target(env: &mut Env, state: &EntityRenderState) -> Result<bool> {
    unique::get(env, state, &CHAMS, |_| Ok(false))
}

pub fn set_chams_target(env: &mut Env, state: &EntityRenderState) -> Result<()> {
    unique::set(env, state, &CHAMS, true)
}
