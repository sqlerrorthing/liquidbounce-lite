use client::Client;
use client::event::{
    MouseButtonEvent, MouseRotationEvent, MouseScrollEvent, MouseScrollInHotbarEvent,
};
use client::input::button_changed;
use module::{Input, InputAction};
use patchit::Result;
use patchit::prelude::*;

use crate::java::java;
use crate::net::minecraft::client::MouseHandler;
use crate::net::minecraft::client::input::MouseButtonInfo;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::{click_gui, keys};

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

    #[inject(
        method = "onScroll",
        at = invoke("Lnet/minecraft/client/gui/Gui;overlay()Lnet/minecraft/client/gui/screens/Overlay;"),
        cancellable
    )]
    fn wheel_turned(
        &self,
        env: &mut Env,
        _window: i64,
        horizontal: f64,
        vertical: f64,
        ci: &mut CallbackInfo,
    ) -> Result<()> {
        let screen = java!(env, self.minecraft().gui().screen());
        let event = Client::get().bus().post(MouseScrollEvent {
            horizontal,
            vertical,
            screen_open: !screen.is_null(),
            cancelled: false,
        });
        if event.cancelled {
            ci.cancel(env)?;
        }
        Ok(())
    }

    #[inject(
        method = "onScroll",
        at = invoke("Lnet/minecraft/client/player/LocalPlayer;isSpectator()Z"),
        cancellable
    )]
    fn scroll_in_hotbar(env: &mut Env, ci: &mut CallbackInfo) -> Result<()> {
        let event = MouseScrollInHotbarEvent { cancelled: false };
        if Client::get().bus().post(event).cancelled {
            ci.cancel(env)?;
        }
        Ok(())
    }
}
