use configuration::{Config, Toggleable};
use events::{Ctx, Priority};
use module::{InputAction, Key, Module, ModuleCtx, handlers, keys, module};

use super::FreeLook;
use crate::Easing;
use crate::event::{
    KeyboardKeyEvent, MouseButtonEvent, MouseScrollEvent, MouseScrollInHotbarEvent, Perspective,
    PerspectiveEvent,
};
use crate::input::is_key_held;

const MIN_DISTANCE: f32 = 1.0;
const MAX_DISTANCE: f32 = 48.0;

/// Moves the camera smoothly to its distance.
#[derive(Config, Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    /// How much of the way the camera moves in a tick.
    #[config(range = 0.1..=1.0, default = 0.6)]
    pub speed: f32,
    pub easing: Easing,
}

/// Changes the distance with the mouse wheel.
#[derive(Config, Debug, Clone, Copy, PartialEq)]
pub struct ScrollAdjust {
    /// The wheel only counts while this is held.
    #[config(default = Some(Key::keyboard(keys::LEFT_CONTROL)))]
    pub modifier: Option<Key>,
    #[config(range = 0.1..=2.0, default = 0.3)]
    pub sensitivity: f32,
    /// Keeps the distance as the new camera distance.
    pub remember_scrolled: bool,
    /// Only while you look around with FreeLook.
    pub require_free_look: bool,
}

/// Lets the camera go through walls in third person.
#[module(category = Render, name = "CameraClip")]
#[derive(Debug)]
pub struct CameraClip {
    #[config(range = MIN_DISTANCE..=MAX_DISTANCE, default = 4.0, suffix = "blocks")]
    pub camera_distance: f32,
    #[config(default = Toggleable::enabled(Animation::default()))]
    pub animation: Toggleable<Animation>,
    #[config(default = Toggleable::enabled(ScrollAdjust::default()))]
    pub scroll_adjust: Toggleable<ScrollAdjust>,
    /// The distance to use instead of `camera_distance` since the wheel was turned.
    #[config(skip)]
    scrolled: Option<f32>,
    /// Whether the last tick showed the player.
    #[config(skip)]
    is_third_person: bool,
}

impl Module for CameraClip {
    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.end_scrolling();
        self.is_third_person = false;
    }
}

#[handlers]
impl CameraClip {
    /// After every module that picks the perspective.
    #[on(priority = Priority::LOW)]
    fn perspective(&mut self, event: &mut PerspectiveEvent) {
        self.is_third_person = event.perspective != Perspective::FirstPerson;
        if !self.is_third_person || !self.scroll_adjust.enabled {
            self.end_scrolling();
        }

        event.no_clip = true;
        if !self.animation.enabled {
            // In first person too, so that the camera is there from the start.
            event.distance = self.distance();
            return;
        }
        if event.last_perspective != event.perspective {
            event.last_distance = 0.0;
        }
        if self.is_third_person {
            let progress = self.animation.easing.transform(self.animation.speed);
            event.distance =
                event.last_distance + (self.distance() - event.last_distance) * progress;
        }
    }

    #[on]
    fn scroll(&mut self, event: &MouseScrollEvent, cx: &mut Ctx<'_, Self>) {
        if !event.screen_open && self.scrolls(cx) {
            let distance = self.distance() + event.vertical as f32 * self.scroll_adjust.sensitivity;
            self.scrolled = Some(distance.clamp(MIN_DISTANCE, MAX_DISTANCE));
        }
    }

    #[on]
    fn keep_slot(&mut self, event: &mut MouseScrollInHotbarEvent, cx: &mut Ctx<'_, Self>) {
        if self.scrolls(cx) {
            event.cancelled = true;
        }
    }

    #[on]
    fn key(&mut self, event: &KeyboardKeyEvent) {
        self.key_changed(event.key, event.action);
    }

    #[on]
    fn button(&mut self, event: &MouseButtonEvent) {
        self.key_changed(event.key, event.action);
    }
}

impl CameraClip {
    /// How far the camera is from the player, once it is there.
    pub fn distance(&self) -> f32 {
        self.scrolled.unwrap_or(self.camera_distance)
    }

    /// Whether the mouse wheel changes the distance now.
    fn scrolls(&self, cx: &Ctx<'_, Self>) -> bool {
        let scroll = &self.scroll_adjust;
        let is_held = |key| bindings::with_env(|env| is_key_held(env, key));
        let looks_freely = || {
            cx.modules()
                .is_some_and(|modules| modules.is_running::<FreeLook>())
        };
        scroll.enabled
            && self.is_third_person
            && (!scroll.require_free_look || looks_freely())
            && scroll.modifier.is_none_or(is_held)
    }

    fn key_changed(&mut self, key: Key, action: InputAction) {
        if action == InputAction::Release && self.scroll_adjust.modifier == Some(key) {
            self.end_scrolling();
        }
    }

    fn end_scrolling(&mut self) {
        if let Some(distance) = self.scrolled.take()
            && self.scroll_adjust.remember_scrolled
        {
            self.camera_distance = distance;
        }
    }
}
