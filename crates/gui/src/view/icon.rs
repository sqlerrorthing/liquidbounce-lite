//! Icons that do something when they are clicked.

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, px,
};
use gpui_component::{Icon, h_flex};

use super::ClickGui;
use super::hint::hint;
use super::theme::mix;

impl ClickGui {
    /// An icon with a tooltip that tells what it `does`. It is dim while there is nothing to
    /// do.
    pub(super) fn icon_button(
        &self,
        id: String,
        icon: &'static str,
        does: &'static str,
        is_on: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let palette = self.palette;
        let on = self.motion.switch(&format!("on-{id}"), is_on, window);
        let hovered = self.motion.hover(&id, window) * on;
        let hover = palette.control_hover;
        let color = mix(palette.muted, palette.text, hovered);
        h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .flex_none()
            .size(px(20.0))
            .justify_center()
            .rounded(px(5.0))
            .bg(mix(hover.opacity(0.0), hover, hovered))
            .child(Icon::empty().path(icon).size(px(13.0)).text_color(mix(
                palette.faint.opacity(0.5),
                color,
                on,
            )))
            .when(is_on, |button| {
                let button = button.cursor_pointer().active(|button| button.opacity(0.7));
                hint(button, does, palette)
            })
    }
}
