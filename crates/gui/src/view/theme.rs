//! Colors and icons.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{App, AssetSource, Hsla, Rgba, SharedString, hsla, px, rgb, rgba};
use gpui_component::{Theme, ThemeMode};
use module::Category;

use crate::platform::FONT;

/// The colors of the GUI. Most are see-through, for the game behind it.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) accent: Hsla,
    pub(super) backdrop: Hsla,
    pub(super) window: Hsla,
    pub(super) sidebar: Hsla,
    pub(super) card: Hsla,
    pub(super) card_hover: Hsla,
    pub(super) control: Hsla,
    pub(super) control_hover: Hsla,
    pub(super) border: Hsla,
    pub(super) text: Hsla,
    pub(super) muted: Hsla,
    pub(super) faint: Hsla,
}

impl Palette {
    pub(super) fn new(accent: Rgba) -> Self {
        let white = |alpha| hsla(0.0, 0.0, 1.0, alpha);
        Self {
            accent: accent.into(),
            backdrop: rgba(0x0000_0059).into(),
            window: rgba(0x1011_16F2).into(),
            sidebar: rgba(0x0000_0040).into(),
            card: white(0.035),
            card_hover: white(0.06),
            control: white(0.07),
            control_hover: white(0.12),
            border: white(0.08),
            text: rgb(0x00ED_EEF3).into(),
            muted: rgb(0x009A_9CAB).into(),
            faint: rgb(0x0068_6A7A).into(),
        }
    }

    /// The color of text on the accent color.
    pub(super) fn on_accent(&self) -> Hsla {
        let Rgba { r, g, b, .. } = self.accent.into();
        if r * 0.30 + g * 0.59 + b * 0.11 > 0.65 {
            rgb(0x0010_1116).into()
        } else {
            rgb(0x00FF_FFFF).into()
        }
    }

    /// Makes the components of gpui-kit look like the rest.
    pub(super) fn apply(&self, cx: &mut App) {
        Theme::change(ThemeMode::Dark, None, cx);
        let palette = *self;
        Theme::update(cx, |theme| {
            theme.font_family = FONT.into();
            theme.mono_font_family = FONT.into();
            theme.font_size = px(14.0);
            theme.radius = px(6.0);
            theme.radius_lg = px(10.0);
            let accent = palette.accent;
            let colors = &mut theme.colors;
            colors.background = palette.window.alpha(1.0);
            colors.foreground = palette.text;
            colors.muted_foreground = palette.muted;
            colors.border = palette.border;
            colors.input = palette.border;
            colors.popover = rgb(0x0017_1920).into();
            colors.popover_foreground = palette.text;
            colors.caret = accent;
            colors.ring = accent;
            colors.selection = accent.opacity(0.4);
            colors.primary = accent;
            colors.primary_hover = accent.opacity(0.9);
            colors.primary_active = accent.opacity(0.8);
            colors.primary_foreground = palette.on_accent();
            colors.slider_bar = accent;
            colors.slider_thumb = rgb(0x00FF_FFFF).into();
            colors.switch = palette.control_hover;
            colors.switch_thumb = rgb(0x00FF_FFFF).into();
        });
    }
}

pub(super) const fn category_icon(category: Option<Category>) -> &'static str {
    match category {
        None => "icons/layout-dashboard.svg",
        Some(Category::Combat) => "icons/swords.svg",
        Some(Category::Player) => "icons/user.svg",
        Some(Category::Movement) => "icons/footprints.svg",
        Some(Category::Render) => "icons/eye.svg",
        Some(Category::World) => "icons/globe.svg",
        Some(Category::Misc) => "icons/box.svg",
        Some(Category::Exploit) => "icons/bug.svg",
        Some(Category::Fun) => "icons/gamepad-2.svg",
        Some(Category::Client) => "icons/settings.svg",
        Some(Category::Custom(_)) => "icons/puzzle.svg",
    }
}

/// The icons that are not among the ones gpui-kit brings for its components.
const ICONS: [(&str, &[u8]); 7] = [
    (
        "icons/box.svg",
        include_bytes!("../../assets/icons/box.svg"),
    ),
    (
        "icons/bug.svg",
        include_bytes!("../../assets/icons/bug.svg"),
    ),
    (
        "icons/footprints.svg",
        include_bytes!("../../assets/icons/footprints.svg"),
    ),
    (
        "icons/gamepad-2.svg",
        include_bytes!("../../assets/icons/gamepad-2.svg"),
    ),
    (
        "icons/keyboard.svg",
        include_bytes!("../../assets/icons/keyboard.svg"),
    ),
    (
        "icons/puzzle.svg",
        include_bytes!("../../assets/icons/puzzle.svg"),
    ),
    (
        "icons/swords.svg",
        include_bytes!("../../assets/icons/swords.svg"),
    ),
];

pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ICONS.iter().find(|(name, _)| *name == path) {
            Some((_, bytes)) => Ok(Some(Cow::Borrowed(bytes))),
            None => gpui_kit_assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit_assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource;
    use module::Category;

    use super::{Assets, category_icon};

    #[test]
    fn every_category_has_an_icon() {
        let categories = Category::ALL.map(Some).into_iter();
        for category in categories.chain([None, Some(Category::Custom("Scripts"))]) {
            let icon = Assets.load(category_icon(category));
            assert!(icon.is_ok_and(|icon| icon.is_some()), "{category:?}");
        }
    }
}
