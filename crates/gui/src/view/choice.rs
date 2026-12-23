//! One of several options: a field that shows it, and a menu that drops down from it over
//! everything else.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, Bounds, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, deferred, div, hsla, point, px, radians,
};
use gpui_component::{Icon, h_flex, v_flex};
use module::DynModule;

use super::ClickGui;
use super::theme::mix;
use crate::model::title;

const FIELD_HEIGHT: f32 = 28.0;
const OPTION_HEIGHT: f32 = 26.0;
const PADDING: f32 = 4.0;
/// Between the field and the menu.
const GAP: f32 = 4.0;
const MAX_HEIGHT: f32 = 240.0;

/// The menu that is open. There is only one at a time.
pub(super) struct Dropdown {
    id: String,
    /// Where the field and the menu are.
    field: Rc<Cell<Bounds<Pixels>>>,
    menu: Rc<Cell<Bounds<Pixels>>>,
}

impl Dropdown {
    /// Whether the mouse does something with it at `position`.
    pub(super) fn contains(&self, position: gpui::Point<Pixels>) -> bool {
        self.field.get().contains(&position) || self.menu.get().contains(&position)
    }

    pub(super) fn scrolls(&self, position: gpui::Point<Pixels>) -> bool {
        self.menu.get().contains(&position)
    }
}

/// The name of the fold with the menu of a choice.
fn menu(id: &str) -> String {
    format!("menu-{id}")
}

impl ClickGui {
    /// Closes the menu that is open. Returns `false` if there is none.
    pub(super) fn close_dropdown(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(dropdown) = self.dropdown.take() else {
            return false;
        };
        cx.notify();
        // The setting may have gone away with its menu.
        self.motion.shows(&menu(&dropdown.id))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn dropdown(
        &self,
        id: &str,
        module: &Arc<dyn DynModule>,
        path: &str,
        value: &str,
        choices: &[String],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let is_open = self.dropdown.as_ref().is_some_and(|open| open.id == id);
        let fold = menu(id);
        let shown = self.motion.fold(&fold, is_open, window);
        let on = shown.min(1.0);
        let field_id = format!("field-{id}");
        let hovered = self.motion.hover(&field_id, window);
        let place = self.motion.place(&field_id);
        let new = |field: &Rc<Cell<Bounds<Pixels>>>| Dropdown {
            id: id.to_owned(),
            field: field.clone(),
            menu: self.motion.place(&fold),
        };

        let toggle = {
            let dropdown = Cell::new(Some(new(&place)));
            cx.listener(move |gui, _, _, cx| {
                gui.dropdown = if is_open { None } else { dropdown.take() };
                cx.notify();
            })
        };
        let shows = title(value);
        let label = div().w_full().truncate().child(shows);
        let label = self
            .motion
            .swap(&format!("value-{id}"), value, label, window);
        let field = h_flex()
            .id(SharedString::from(field_id.clone()))
            .on_hover(Self::hovering(field_id, cx))
            .w_full()
            .h(px(FIELD_HEIGHT))
            .px_2()
            .gap_2()
            .rounded(px(7.0))
            .border_1()
            .border_color(mix(palette.border, palette.accent, on))
            .bg(mix(palette.control, palette.control_hover, hovered.max(on)))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .on_click(toggle)
            .child(div().flex_1().min_w_0().child(label))
            .child(
                Icon::empty()
                    .path("icons/chevron-down.svg")
                    .size(px(14.0))
                    .text_color(mix(palette.muted, palette.accent, on))
                    .rotate(radians(std::f32::consts::PI * shown)),
            );

        let menu = (shown > 0.0).then(|| {
            self.menu(
                id,
                module,
                path,
                value,
                choices,
                (shown, place.get()),
                window,
                cx,
            )
        });
        div()
            .relative()
            .w_full()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(field) = bounds.first() {
                    place.set(*field);
                }
            })
            .child(field)
            .children(menu)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
    fn menu(
        &self,
        id: &str,
        module: &Arc<dyn DynModule>,
        path: &str,
        value: &str,
        choices: &[String],
        (shown, field): (f32, Bounds<Pixels>),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let options: Vec<_> = choices
            .iter()
            .enumerate()
            .map(|(index, choice)| {
                // One after the other.
                let delay = (index as f32 * 0.12).min(0.6);
                let shown = (shown * 1.6 - delay).clamp(0.0, 1.0);
                let is_chosen = choice == value;
                self.menu_option((id, module, path), choice, is_chosen, shown, window, cx)
            })
            .collect();
        let height = (choices.len() as f32 * OPTION_HEIGHT + 2.0 * PADDING).min(MAX_HEIGHT);
        let options = v_flex()
            .id(SharedString::from(format!("options-{id}")))
            .w_full()
            .max_h(px(MAX_HEIGHT))
            .overflow_y_scroll()
            .p(px(PADDING))
            .children(options);

        // Upwards if there is no room below.
        let screen = window.viewport_size().height;
        let below = screen - field.bottom();
        let is_above = below < px(height + 2.0 * GAP) && field.top() > below;
        let (top, anchor) = if is_above {
            (-GAP, Anchor::BottomLeft)
        } else {
            (FIELD_HEIGHT + GAP, Anchor::TopLeft)
        };
        let menu = div()
            .id(SharedString::from(format!("dropdown-{id}")))
            .w(field.size.width)
            .occlude()
            // The panel below would take the focus.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .rounded(px(9.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.popover)
            .opacity(shown.min(1.0))
            .shadow(vec![BoxShadow {
                color: hsla(0.0, 0.0, 0.0, 0.45),
                offset: point(px(0.0), px(6.0)),
                blur_radius: px(14.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .child(self.motion.wrap(&menu(id), shown, options));
        div()
            .absolute()
            .left_0()
            .top(px(top))
            .child(
                deferred(
                    anchored()
                        .anchor(anchor)
                        .snap_to_window_with_margin(px(GAP))
                        .child(menu),
                )
                .with_priority(1),
            )
            .into_any_element()
    }

    fn menu_option(
        &self,
        (id, module, path): (&str, &Arc<dyn DynModule>, &str),
        choice: &str,
        is_chosen: bool,
        shown: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let id = format!("{id}.{choice}");
        let chosen = self.motion.switch(&format!("on-{id}"), is_chosen, window);
        let hovered = self.motion.hover(&id, window);
        let choose = {
            let (module, path, choice) = (module.clone(), path.to_owned(), choice.to_owned());
            cx.listener(move |gui, _, _, cx| {
                gui.actions.select(&module, &path, choice.clone());
                gui.close_dropdown(cx);
            })
        };
        let background = palette.control_hover;
        h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .relative()
            .left(px(-8.0) * (1.0 - shown))
            .opacity(shown)
            .w_full()
            .h(px(OPTION_HEIGHT))
            .flex_none()
            .px_2()
            .gap_2()
            .rounded(px(6.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .bg(mix(
                mix(background.opacity(0.0), background, hovered),
                palette.accent.opacity(0.18 + 0.1 * hovered),
                chosen,
            ))
            .text_color(mix(
                mix(palette.muted, palette.text, hovered),
                palette.accent,
                chosen,
            ))
            .on_click(choose)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .pl(px(3.0) * hovered)
                    .child(title(choice)),
            )
            .child(
                Icon::empty()
                    .path("icons/check.svg")
                    .size(px(13.0))
                    .text_color(palette.accent.opacity(chosen)),
            )
            .into_any_element()
    }
}
