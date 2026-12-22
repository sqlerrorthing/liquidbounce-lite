//! Per-type settings of a value: a slider's range, a text field's length limit, ...
//!
//! Every value type picks its own options type through [`Setting`]. In
//! `#[derive(Config)]`, field attributes that are not reserved (`name`, `key`, `id`,
//! `description`, `default`, `skip`, `listener`, `on_changed`, `visible`) set fields of that type:
//! `#[config(range = 0.0..=5.0)]` becomes `options.range = Some(0.0..=5.0)` and a bare
//! flag like `#[config(multiline)]` becomes `options.multiline = true`.

use std::any::Any;
use std::ops::RangeInclusive;

/// Declares the options type of a value type.
pub trait Setting {
    type Options: Any + Send + Sync;

    /// The options of a field that sets none.
    const OPTIONS: Self::Options;
}

/// Options of integers and floats; a number with a `range` is a slider.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberOptions<T> {
    pub range: Option<RangeInclusive<T>>,
    pub step: Option<T>,
    pub suffix: Option<&'static str>,
}

impl<T> NumberOptions<T> {
    pub const NONE: Self = Self {
        range: None,
        step: None,
        suffix: None,
    };
}

/// Options of `String`s.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextOptions {
    /// Longer text is cut to this many characters.
    pub max_chars: Option<usize>,
    pub multiline: bool,
}

impl TextOptions {
    pub const NONE: Self = Self {
        max_chars: None,
        multiline: false,
    };
}

impl Setting for bool {
    type Options = ();
    const OPTIONS: () = ();
}

macro_rules! number_settings {
    ($($ty:ty),*) => {$(
        impl Setting for $ty {
            type Options = NumberOptions<$ty>;
            const OPTIONS: Self::Options = NumberOptions::NONE;
        }
    )*};
}

number_settings!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, f32, f64);

impl Setting for String {
    type Options = TextOptions;
    const OPTIONS: TextOptions = TextOptions::NONE;
}

/// The options of a list apply to each item.
impl<T: Setting> Setting for Vec<T> {
    type Options = T::Options;
    const OPTIONS: T::Options = T::OPTIONS;
}
