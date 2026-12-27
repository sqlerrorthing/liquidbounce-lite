//! Colors and icons.

use gpui::{App, Hsla, Rgba, hsla, px, rgb, rgba};
use gpui_component::{Theme, ThemeMode};
use module::Category;

use crate::platform::FONT;

/// The colors of the GUI. Most are see-through, for the game behind it.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub(crate) accent: Hsla,
    pub(crate) window: Hsla,
    pub(crate) popover: Hsla,
    pub(crate) card: Hsla,
    pub(crate) card_hover: Hsla,
    pub(crate) control: Hsla,
    pub(crate) control_hover: Hsla,
    pub(crate) border: Hsla,
    pub(crate) text: Hsla,
    pub(crate) muted: Hsla,
    pub(crate) faint: Hsla,
}

impl Palette {
    pub(crate) fn new(accent: Rgba) -> Self {
        let white = |alpha| hsla(0.0, 0.0, 1.0, alpha);
        Self {
            accent: accent.into(),
            window: rgba(0x1011_16F2).into(),
            popover: rgb(0x0017_1920).into(),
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
    pub(crate) fn on_accent(&self) -> Hsla {
        let Rgba { r, g, b, .. } = self.accent.into();
        if r * 0.30 + g * 0.59 + b * 0.11 > 0.65 {
            rgb(0x0010_1116).into()
        } else {
            rgb(0x00FF_FFFF).into()
        }
    }

    /// Makes the components of gpui-kit look like the rest.
    pub(crate) fn apply(&self, cx: &mut App) {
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
            colors.popover = palette.popover;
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

/// The color at `phase` of the way between two colors, blended as they show: a transparent
/// one does not turn the other gray.
pub(crate) fn mix(from: Hsla, to: Hsla, phase: f32) -> Hsla {
    let phase = phase.clamp(0.0, 1.0);
    let (from, to): (Rgba, Rgba) = (from.into(), to.into());
    let a = from.a + (to.a - from.a) * phase;
    if a <= 0.0 {
        return gpui::transparent_black();
    }
    let channel = |from_: f32, to_: f32| (from_ * from.a * (1.0 - phase) + to_ * to.a * phase) / a;
    Rgba {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
        a,
    }
    .into()
}

pub(crate) const fn category_icon(category: Category) -> &'static str {
    match category {
        Category::Combat => "icons/swords.svg",
        Category::Player => "icons/user.svg",
        Category::Movement => "icons/footprints.svg",
        Category::Render => "icons/eye.svg",
        Category::World => "icons/globe.svg",
        Category::Misc => "icons/box.svg",
        Category::Exploit => "icons/bug.svg",
        Category::Fun => "icons/gamepad-2.svg",
        Category::Client => "icons/settings.svg",
        Category::Custom(_) => "icons/puzzle.svg",
    }
}

gpui_kit_assets::icon_assets!(
    pub(crate) Assets,
    [
        // The categories.
        Box, Bug, Eye, Footprints, Gamepad2, Globe, Puzzle, Settings, Swords, User,
        // The rest of the GUI.
        ArrowLeft, ChevronDown, Close, Keyboard, LayoutDashboard, LayoutGrid, RotateCcw, Search,
        Trash,
        // The HUD and what can be added to it.
        Bell, CircleAlert, CircleCheck, Drumstick, Heart, Info, Power, Shield, Sparkles, Wind,
        // The components of gpui-kit.
        Check, ChevronLeft, ChevronRight, ChevronsUpDown, Copy, Loader, Minus, Plus,
    ]
);

#[cfg(test)]
mod tests {
    use gpui::{AssetSource, hsla};
    use module::Category;

    use super::{Assets, category_icon, mix};

    #[test]
    fn colors_are_mixed_as_they_show() {
        let color = hsla(0.6, 1.0, 0.5, 0.5);
        let none = color.opacity(0.0);
        assert!(mix(none, color, 0.0).a.abs() < 0.001);
        let half = mix(hsla(0.0, 0.0, 0.0, 0.0), color, 0.5);
        assert!((half.h - 0.6).abs() < 0.001 && (half.l - 0.5).abs() < 0.001);
        assert!((half.a - 0.25).abs() < 0.001);
    }

    #[test]
    fn every_category_has_an_icon() {
        let categories = Category::ALL.into_iter();
        for category in categories.chain([Category::Custom("Scripts")]) {
            let icon = Assets.load(category_icon(category));
            assert!(icon.is_ok_and(|icon| icon.is_some()), "{category:?}");
        }
    }
}
