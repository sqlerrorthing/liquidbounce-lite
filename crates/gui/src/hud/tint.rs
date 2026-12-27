use configuration::{Color, Config};
use gpui::Hsla;

use super::color;
use crate::theme::Palette;

/// Where a component has its color from.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TintSource {
    /// The one all of the GUI has.
    Accent,
    Custom,
}

/// The settings for the color of a component: the common accent, or one of its own. To be
/// used with `#[config(flatten)]`.
#[derive(Config, Debug, Clone, PartialEq)]
pub struct Tint {
    #[config(default = TintSource::Accent)]
    pub color: TintSource,
    #[config(default = Color::rgb(255, 255, 255), visible = Self::is_custom)]
    pub custom_color: Color,
}

impl Tint {
    fn is_custom(&self) -> bool {
        self.color == TintSource::Custom
    }

    pub(crate) fn color(&self, palette: Palette) -> Hsla {
        match self.color {
            TintSource::Accent => palette.accent,
            TintSource::Custom => color(self.custom_color),
        }
    }
}
