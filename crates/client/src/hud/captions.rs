//! The subtitles of the game, which it tells while it would draw them.

use std::cell::RefCell;

use super::RichText;

/// Where a sound comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionDirection {
    Left,
    Right,
}

/// The subtitle of a sound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caption {
    pub text: RichText,
    pub direction: Option<CaptionDirection>,
    /// How recent it is, from 0 to 255.
    pub brightness: u8,
}

thread_local! {
    static CAPTIONS: RefCell<Vec<Caption>> = const { RefCell::new(Vec::new()) };
}

/// Those that show now. Only the game's thread has them.
pub fn current() -> Vec<Caption> {
    CAPTIONS.with_borrow(Clone::clone)
}

/// The game starts to draw them.
pub fn clear() {
    CAPTIONS.with_borrow_mut(Vec::clear);
}

/// It would draw an arrow, and next to it the text that comes next.
pub fn push_arrow(direction: CaptionDirection) {
    CAPTIONS.with_borrow_mut(|captions| {
        captions.push(Caption {
            text: RichText::default(),
            direction: Some(direction),
            brightness: 0,
        });
    });
}

pub fn push_text(text: RichText, brightness: u8) {
    CAPTIONS.with_borrow_mut(|captions| {
        let direction = captions
            .pop_if(|caption| caption.text.is_empty())
            .and_then(|caption| caption.direction);
        captions.push(Caption {
            text,
            direction,
            brightness,
        });
    });
}
