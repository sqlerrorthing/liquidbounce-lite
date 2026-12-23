use client::Client;
use client::event::MouseRotationEvent;
use module::{Input, InputAction, keys};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::MouseHandler;
use crate::net::minecraft::client::input::MouseButtonInfo;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::{camera, click_gui};

#[mixin(target = MouseHandler)]
pub struct MouseHandlerMixin;

#[mixin_impl]
impl MouseHandlerMixin {
    #[inject(method = "onButton", at = head)]
    fn button(
        &self,
        env: &mut Env,
        _window: i64,
        button: MouseButtonInfo,
        action: i32,
    ) -> Result<()> {
        let action = if action == 0 {
            InputAction::Release
        } else {
            InputAction::Press
        };
        let input = Input::mouse(button.button(env)?, action);
        let minecraft = self.minecraft(env)?;
        if input == Input::mouse(keys::MOUSE_MIDDLE, InputAction::Press)
            && minecraft.gui(env)?.screen(env)?.is_null()
        {
            camera::teleport(env, &minecraft)?;
        }
        let modifiers = button.modifiers(env)?;
        click_gui::with(|overlay| overlay.input(env, &minecraft, input, modifiers))
    }

    /// Handlers may turn something else instead.
    #[wrap_with_condition(
        method = "turnPlayer",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;turn(DD)V")
    )]
    fn turn_player(_player: LocalPlayer, delta_x: f64, delta_y: f64) -> bool {
        let event = Client::get().bus().post(MouseRotationEvent {
            delta_x,
            delta_y,
            cancelled: false,
        });
        if !event.cancelled {
            Client::get().rotations().turn(delta_x, delta_y);
        }
        !event.cancelled
    }

    #[inject(method = "onScroll", at = head)]
    fn scroll(_window: i64, x: f64, y: f64) -> Result<()> {
        click_gui::with(|overlay| {
            overlay.scroll(x, y);
            Ok(())
        })
    }
}
