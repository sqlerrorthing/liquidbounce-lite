//! What moves. Every moving value has a name and follows its target like a
//! spring, so one that changes its mind halfway goes on from where it is.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Bounds, Div, IntoElement, ParentElement, Pixels, SpringConfig, SpringState, Styled,
    Window, div,
};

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

type Place = Rc<Cell<Bounds<Pixels>>>;

/// Something that turns into something else.
struct Swap {
    /// Tells what it is.
    key: String,
    /// The height of what it was.
    from: Pixels,
}

#[derive(Default)]
struct Springs {
    springs: HashMap<String, Spring>,
    /// Where things are, once they have been laid out. Those that fold are here with all
    /// of their height.
    places: HashMap<String, Place>,
    swaps: HashMap<String, Swap>,
    /// What the mouse is over.
    hovered: HashSet<String>,
    frame: usize,
}

/// The moving values of the GUI.
#[derive(Default)]
pub(crate) struct Motion(RefCell<Springs>);

impl Motion {
    /// Everything is where it should be the next time.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Forgets what the last frame did not have, and with it that the mouse was there.
    pub(crate) fn next_frame(&mut self) {
        let Springs {
            springs,
            places,
            swaps,
            hovered,
            frame,
        } = self.0.get_mut();
        springs.retain(|_, spring| spring.used == *frame);
        places.retain(|id, _| springs.contains_key(id));
        swaps.retain(|id, _| springs.contains_key(id));
        hovered.retain(|id| springs.contains_key(id));
        *frame += 1;
    }

    /// The value `id` on its way to `target`. A new one is there already.
    pub(crate) fn follow(&self, id: &str, target: f32, lively: bool, window: &Window) -> f32 {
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
    pub(crate) fn switch(&self, id: &str, is_on: bool, window: &Window) -> f32 {
        let target = f32::from(u8::from(is_on));
        self.follow(id, target, false, window).clamp(0.0, 1.0)
    }

    /// The same for something that folds out. It can be a bit more than 1 for a moment.
    pub(crate) fn fold(&self, id: &str, is_open: bool, window: &Window) -> f32 {
        let target = f32::from(u8::from(is_open));
        self.follow(id, target, is_open, window).max(0.0)
    }

    /// The same for something that was not there before: a new one comes from 0.
    pub(crate) fn appear(&self, id: &str, is_there: bool, window: &Window) -> f32 {
        if !self.0.borrow().springs.contains_key(id) {
            self.follow(id, 0.0, false, window);
        }
        self.fold(id, is_there, window)
    }

    /// Whether some of the fold `id` still shows.
    pub(crate) fn shows(&self, id: &str) -> bool {
        let springs = self.0.borrow();
        let spring = springs.springs.get(id);
        spring.is_some_and(|spring| spring.state(Instant::now()).position > 0.0)
    }

    /// Cuts `content` off where the fold `id` ends for now.
    pub(crate) fn wrap(&self, id: &str, shown: f32, content: impl IntoElement) -> AnyElement {
        let place = self.place(id);
        #[allow(clippy::float_cmp)]
        let height = (shown != 1.0).then(|| place.get().size.height * shown);
        Self::cut(place, height, content)
            .when(height.is_some(), |fold| fold.opacity(shown.min(1.0)))
            .into_any_element()
    }

    /// Shows only `height` of `content`, and all of it if there is none. Remembers the place
    /// of the whole content.
    fn cut(place: Place, height: Option<Pixels>, content: impl IntoElement) -> Div {
        div()
            .w_full()
            .flex_none()
            .overflow_hidden()
            .when_some(height, |cut, height| cut.h(height))
            .on_children_prepainted(move |bounds, window, _| {
                if let Some(content) = bounds.first() {
                    let is_new = place.replace(*content).size.height != content.size.height;
                    if is_new && height.is_some() {
                        window.request_animation_frame();
                    }
                }
            })
            .child(div().w_full().child(content))
    }

    /// Where the thing `id` was in the last frame. Its name has to be that of a moving
    /// value, too.
    pub(crate) fn place(&self, id: &str) -> Place {
        let mut springs = self.0.borrow_mut();
        springs.places.entry(id.to_owned()).or_default().clone()
    }

    /// Shows `content`. With another `key` it is something new: that fades in, while the
    /// height goes from that of the old one to its own.
    pub(crate) fn swap(
        &self,
        id: &str,
        key: &str,
        content: impl IntoElement,
        window: &Window,
    ) -> AnyElement {
        let shown = self.follow(id, 1.0, true, window);
        let place = self.place(id);
        let height = place.get().size.height;
        let (shown, from) = {
            let mut springs = self.0.borrow_mut();
            let Springs { springs, swaps, .. } = &mut *springs;
            let swap = swaps.entry(id.to_owned()).or_insert_with(|| Swap {
                key: key.to_owned(),
                from: height,
            });
            let mut shown = shown;
            if swap.key != key {
                key.clone_into(&mut swap.key);
                swap.from += (height - swap.from) * shown;
                shown = 0.0;
                if let Some(spring) = springs.get_mut(id) {
                    let state = SpringState {
                        position: 0.0,
                        velocity: 0.0,
                    };
                    spring.was = (state, Instant::now());
                    spring.config = LIVELY;
                }
                window.request_animation_frame();
            }
            (shown, swap.from)
        };
        #[allow(clippy::float_cmp)]
        let moving = (shown != 1.0).then_some(from + (height - from) * shown);
        Self::cut(place, moving, content)
            .when(moving.is_some(), |swap| swap.opacity(shown.clamp(0.0, 1.0)))
            .into_any_element()
    }

    /// Tells whether the mouse is over `id`.
    pub(crate) fn set_hovered(&mut self, id: &str, is_hovered: bool) {
        let hovered = &mut self.0.get_mut().hovered;
        if is_hovered {
            hovered.insert(id.to_owned());
        } else {
            hovered.remove(id);
        }
    }

    /// How much the mouse is over `id`, from 0 to 1. Its element has to
    /// [report](Self::set_hovered) the mouse.
    pub(crate) fn hover(&self, id: &str, window: &Window) -> f32 {
        let is_hovered = self.0.borrow().hovered.contains(id);
        self.switch(id, is_hovered, window)
    }
}
