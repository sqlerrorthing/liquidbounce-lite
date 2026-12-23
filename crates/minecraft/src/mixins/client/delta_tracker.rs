use client::Client;
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::DeltaTracker_Timer;

#[mixin(target = DeltaTracker_Timer)]
pub struct DeltaTrackerTimerMixin;

#[mixin_impl]
impl DeltaTrackerTimerMixin {
    /// Changes how many ticks a frame advances the game by.
    #[inject(
        method = "advanceGameTime(J)I",
        at = field("Lnet/minecraft/client/DeltaTracker$Timer;deltaTicks:F", put, shift = after)
    )]
    fn scale_time(&self, env: &mut Env) -> Result<()> {
        let ticks = self.delta_ticks(env)?;
        self.set_delta_ticks(env, Client::get().timer().scale_frame(ticks))?;
        Ok(())
    }

    /// Between two ticks, a game that is held back would show the last one again and again,
    /// which shakes all that moves.
    #[modify_return_value(method = "getGameTimeDeltaPartialTick")]
    fn stand_still(original: f32) -> f32 {
        if Client::get().timer().is_held() {
            1.0
        } else {
            original
        }
    }
}
