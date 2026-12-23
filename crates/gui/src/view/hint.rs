//! The tooltip: what a module or a setting is for.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyView, App, AppContext, Context, IntoElement, ParentElement, Render,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, ease_out_quint, px,
};

use super::theme::Palette;

/// Long enough to not flicker while the mouse passes.
const DELAY: Duration = Duration::from_millis(350);

struct Hint {
    text: SharedString,
    palette: Palette,
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        div()
            .max_w(px(260.0))
            .px_2p5()
            .py_1p5()
            .rounded(px(8.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.popover)
            .shadow_md()
            .text_size(px(12.0))
            .text_color(palette.text)
            .child(self.text.clone())
            .with_animation(
                "hint",
                Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
                |hint, shown| hint.opacity(shown).mt(px(6.0) * (1.0 - shown)),
            )
    }
}

/// Shows `text` once the mouse rests on `element`.
pub(super) fn hint(
    element: Stateful<gpui::Div>,
    text: impl Into<SharedString>,
    palette: Palette,
) -> Stateful<gpui::Div> {
    let text = text.into();
    let build = move |_: &mut Window, cx: &mut App| -> AnyView {
        let text = text.clone();
        cx.new(|_| Hint { text, palette }).into()
    };
    element.tooltip_show_delay(DELAY).tooltip(build)
}
