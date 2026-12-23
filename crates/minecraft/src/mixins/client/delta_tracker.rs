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
        let speed = Client::get().timer().speed();
        if speed != 1.0 {
            let ticks = self.delta_ticks(env)?;
            self.set_delta_ticks(env, ticks * speed)?;
        }
        Ok(())
    }
}
