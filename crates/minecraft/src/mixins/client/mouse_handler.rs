use module::{Input, InputAction};
use patchit::Result;
use patchit::prelude::*;

use crate::click_gui;
use crate::net::minecraft::client::MouseHandler;
use crate::net::minecraft::client::input::MouseButtonInfo;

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
        let modifiers = button.modifiers(env)?;
        let minecraft = self.minecraft(env)?;
        click_gui::with(|overlay| overlay.input(env, &minecraft, input, modifiers))
    }

    #[inject(method = "onScroll", at = head)]
    fn scroll(_window: i64, x: f64, y: f64) -> Result<()> {
        click_gui::with(|overlay| {
            overlay.scroll(x, y);
            Ok(())
        })
    }
}
