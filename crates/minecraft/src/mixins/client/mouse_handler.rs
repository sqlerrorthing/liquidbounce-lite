use client::Client;
use client::event::{MouseButtonEvent, MouseRotationEvent};
use client::input::button_changed;
use module::keys::MOUSE_MIDDLE;
use module::{Input, InputAction};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::MouseHandler;
use crate::net::minecraft::client::input::MouseButtonInfo;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::{camera, click_gui, keys};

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
        let minecraft = self.minecraft(env)?;
        let (code, is_down) = (button.button(env)?, action != 0);
        button_changed(code, is_down);
        if is_down {
            keys::button_pressed(env, &minecraft, code)?;
        }
        let action = if is_down {
            InputAction::Press
        } else {
            InputAction::Release
        };
        let input = Input::mouse(code, action);
        if input == Input::mouse(MOUSE_MIDDLE, InputAction::Press)
            && minecraft.gui(env)?.screen(env)?.is_null()
        {
            camera::teleport(env, &minecraft)?;
        }
        let modifiers = button.modifiers(env)?;
        click_gui::input(env, &minecraft, input, modifiers, |screen_open| {
            let event = MouseButtonEvent::new(input, modifiers, screen_open);
            Client::get().bus().post(event);
        })
    }

    /// Handlers may turn something else instead. The game asks for a turn in every frame,
    /// also while the mouse rests.
    #[wrap_with_condition(
        method = "turnPlayer",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;turn(DD)V")
    )]
    fn turn_player(_player: LocalPlayer, delta_x: f64, delta_y: f64) -> bool {
        if delta_x != 0.0 || delta_y != 0.0 {
            Client::get().input().mouse_moved();
        }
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
