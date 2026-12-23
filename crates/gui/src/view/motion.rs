//! What moves in the GUI. Every moving value has a name and follows its target like a
//! spring, so one that changes its mind halfway goes on from where it is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Pixels, SpringConfig, SpringState,
    Styled, Window, div,
};

use super::ClickGui;

/// Without overshooting: for colors, and for what goes away. Most of the way takes less
/// than a tenth of a second.
const QUICK: SpringConfig = SpringConfig::new(1600.0, 80.0, 1.0);
/// For what comes: it goes a bit too far.
const LIVELY: SpringConfig = SpringConfig::new(900.0, 45.0, 1.0);
/// What is closer than this has arrived.
const EPSILON: f32 = 0.002;

struct Spring {
    config: SpringConfig,
    /// How it was at a time.
    was: (SpringState, Instant),
    target: f32,
    /// The last frame that used it.
    used: usize,
}

impl Spring {
    fn state(&self, now: Instant) -> SpringState {
        let (state, since) = self.was;
        let time = now.saturating_duration_since(since).as_secs_f32();
        let state = self.config.step(state, self.target, time);
        if self.config.is_settled(state, self.target, EPSILON) {
            SpringState {
                position: self.target,
                velocity: 0.0,
            }
        } else {
            state
        }
    }
}

#[derive(Default)]
struct Springs {
    springs: HashMap<String, Spring>,
    /// The heights of what folds, once it has been laid out.
    heights: HashMap<String, Rc<Cell<Pixels>>>,
    /// What the mouse is over.
    hovered: HashSet<String>,
    frame: usize,
}

/// The moving values of the GUI.
#[derive(Default)]
pub(super) struct Motion(RefCell<Springs>);

impl Motion {
    /// Everything is where it should be the next time.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Forgets what the last frame did not have, and with it that the mouse was there.
    pub(super) fn next_frame(&mut self) {
        let Springs {
            springs,
            heights,
            hovered,
            frame,
        } = self.0.get_mut();
        springs.retain(|_, spring| spring.used == *frame);
        heights.retain(|id, _| springs.contains_key(id));
        hovered.retain(|id| springs.contains_key(id));
        *frame += 1;
    }

    /// The value `id` on its way to `target`. A new one is there already.
    fn follow(&self, id: &str, target: f32, lively: bool, window: &Window) -> f32 {
        let mut springs = self.0.borrow_mut();
        let (now, frame) = (Instant::now(), springs.frame);
        let Some(spring) = springs.springs.get_mut(id) else {
            let state = SpringState {
                position: target,
                velocity: 0.0,
            };
            let spring = Spring {
                config: QUICK,
                was: (state, now),
                target,
                used: frame,
            };
            springs.springs.insert(id.to_owned(), spring);
            return target;
        };
        spring.used = frame;
        let state = spring.state(now);
        #[allow(clippy::float_cmp)]
        if spring.target != target {
            spring.was = (state, now);
            spring.target = target;
            spring.config = if lively { LIVELY } else { QUICK };
        }
        #[allow(clippy::float_cmp)]
        if state.position != target {
            window.request_animation_frame();
        }
        state.position
    }

    /// How much `id` is on, from 0 to 1.
    pub(super) fn switch(&self, id: &str, is_on: bool, window: &Window) -> f32 {
        let target = f32::from(u8::from(is_on));
        self.follow(id, target, false, window).clamp(0.0, 1.0)
    }

    /// The same for something that folds out. It can be a bit more than 1 for a moment.
    pub(super) fn fold(&self, id: &str, is_open: bool, window: &Window) -> f32 {
        let target = f32::from(u8::from(is_open));
        self.follow(id, target, is_open, window).max(0.0)
    }

    /// Whether some of the fold `id` still shows.
    pub(super) fn shows(&self, id: &str) -> bool {
        let springs = self.0.borrow();
        let spring = springs.springs.get(id);
        spring.is_some_and(|spring| spring.state(Instant::now()).position > 0.0)
    }

    /// Cuts `content` off where the fold `id` ends for now.
    pub(super) fn wrap(&self, id: &str, shown: f32, content: impl IntoElement) -> AnyElement {
        let height = {
            let mut springs = self.0.borrow_mut();
            springs.heights.entry(id.to_owned()).or_default().clone()
        };
        #[allow(clippy::float_cmp)]
        let is_moving = shown != 1.0;
        div()
            .w_full()
            .flex_none()
            .overflow_hidden()
            .when(is_moving, |fold| {
                fold.h(height.get() * shown).opacity(shown.min(1.0))
            })
            .on_children_prepainted(move |bounds, window, _| {
                if let Some(content) = bounds.first() {
                    let is_new = height.replace(content.size.height) != content.size.height;
                    if is_new && is_moving {
                        window.request_animation_frame();
                    }
                }
            })
            .child(div().w_full().child(content))
            .into_any_element()
    }

    /// How much the mouse is over `id`, from 0 to 1. Its element has to
    /// [report](ClickGui::hovering) the mouse.
    pub(super) fn hover(&self, id: &str, window: &Window) -> f32 {
        let is_hovered = self.0.borrow().hovered.contains(id);
        self.switch(id, is_hovered, window)
    }
}

impl ClickGui {
    /// For `on_hover` of the element with that name.
    pub(super) fn hovering(
        id: String,
        cx: &Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |gui, is_hovered: &bool, _, cx| {
            let hovered = &mut gui.motion.0.get_mut().hovered;
            if *is_hovered {
                hovered.insert(id.clone());
            } else {
                hovered.remove(&id);
            }
            cx.notify();
        })
    }
}
