use client::Client;
use client::modules::movement::Sprint;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::player::ClientInput;

#[mixin(target = ClientInput)]
pub struct ClientInputMixin;

#[mixin_impl]
impl ClientInputMixin {
    /// Starting and keeping up a sprint both need a forward impulse.
    #[modify_return_value(method = "hasForwardImpulse")]
    fn omnidirectional_sprint(&self, env: &mut Env, original: bool) -> Result<bool> {
        if !Client::get()
            .modules()
            .is_running_and(Sprint::is_omnidirectional)
        {
            return Ok(original);
        }
        let movement = self.get_move_vector(env)?;
        Ok(movement.x(env)?.abs() > 1.0e-5 || movement.y(env)?.abs() > 1.0e-5)
    }
}
