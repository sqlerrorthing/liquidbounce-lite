//! Something that folds out below its title.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder;
use gpui::{IntoElement, ParentElement, Pixels, Styled, Window, div, ease_out_quint, px};

const TIME: Duration = Duration::from_millis(200);

#[derive(Default)]
pub(super) struct Fold {
    is_open: bool,
    /// When it was opened or closed, and how much of it showed then.
    changed: Option<(Instant, f32)>,
    /// The height of all of it, once it has been laid out.
    height: Rc<Cell<Pixels>>,
}

impl Fold {
    pub(super) fn opened() -> Self {
        Self {
            is_open: true,
            ..Self::default()
        }
    }

    pub(super) const fn is_open(&self) -> bool {
        self.is_open
    }

    pub(super) fn toggle(&mut self) {
        self.changed = Some((Instant::now(), self.shown()));
        self.is_open = !self.is_open;
    }

    /// How much of it shows, from 0 to 1.
    pub(super) fn shown(&self) -> f32 {
        let to = f32::from(u8::from(self.is_open));
        self.changed.map_or(to, |(when, from)| {
            let time = when.elapsed().as_secs_f32() / TIME.as_secs_f32();
            from + (to - from) * ease_out_quint()(time.min(1.0))
        })
    }

    fn is_moving(&self) -> bool {
        self.changed.is_some_and(|(when, _)| when.elapsed() < TIME)
    }

    /// Cuts `content` off where the fold ends for now.
    pub(super) fn wrap(&self, content: impl IntoElement, window: &Window) -> impl IntoElement {
        let is_moving = self.is_moving();
        if is_moving {
            window.request_animation_frame();
        }
        let height = self.height.clone();
        div()
            .w_full()
            .flex_none()
            .overflow_hidden()
            .when(is_moving, |fold| {
                fold.h((self.height.get() * self.shown()).max(px(0.0)))
            })
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(content) = bounds.first() {
                    height.set(content.size.height);
                }
            })
            .child(div().w_full().child(content))
    }
}
