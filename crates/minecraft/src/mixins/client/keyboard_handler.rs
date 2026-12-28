use client::Client;
use client::event::KeyboardKeyEvent;
use module::{Input, InputAction};
use patchit::Result;
use patchit::prelude::*;

use crate::net::minecraft::client::KeyboardHandler;
use crate::net::minecraft::client::input::KeyEvent;
use crate::{click_gui, keys};

#[mixin(target = KeyboardHandler)]
pub struct KeyboardHandlerMixin;

#[mixin_impl]
impl KeyboardHandlerMixin {
    #[inject(method = "keyPress", at = head)]
    fn key(&self, env: &mut Env, _window: i64, action: i32, event: KeyEvent) -> Result<()> {
        let action = match action {
            0 => InputAction::Release,
            1 => InputAction::Press,
            _ => InputAction::Repeat,
        };
        let minecraft = self.minecraft(env)?;
        if action == InputAction::Press {
            let attack = minecraft.options(env)?.key_attack(env)?;
            if attack.matches_key_event(env, &event)? {
                keys::attack_pressed(env, &minecraft)?;
            }
        }
        let input = Input::key(event.key(env)?, action);
        let modifiers = event.modifiers(env)?;
        click_gui::input(env, &minecraft, input, modifiers, |screen_open| {
            let event = KeyboardKeyEvent::new(input, modifiers, screen_open);
            Client::get().bus().post(event);
        })
    }

    #[inject(method = "textInput", at = head)]
    fn text(env: &mut Env, _window: i64, text: JString) -> Result<()> {
        click_gui::with(|overlay| overlay.text(env, &text))
    }
}
