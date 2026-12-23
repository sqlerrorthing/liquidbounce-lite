//! A category: a panel that can be moved around, with its modules folding out below.

use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement, Styled,
    Window, div, hsla, point, px, radians,
};
use gpui_component::{Icon, h_flex, v_flex};
use module::Category;

use super::{ClickGui, Drag};
use crate::theme::{category_icon, mix};

pub(super) const WIDTH: f32 = 232.0;
const HEADER_HEIGHT: f32 = 42.0;
const GAP: f32 = 12.0;
/// Below the search field.
const TOP: f32 = 84.0;

pub(super) struct Panel {
    pub(super) is_open: bool,
    /// How far it was moved from its place.
    pub(super) offset: Point<Pixels>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            is_open: true,
            offset: Point::default(),
        }
    }
}

/// The place of each of `count` panels: side by side in the middle. When there is no room
/// for all, the next row lies over the first, so that all titles show.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn place(index: usize, count: usize, screen: f32) -> Point<Pixels> {
    let columns = (((screen - GAP) / (WIDTH + GAP)) as usize).clamp(1, count.max(1));
    let left = (screen - columns as f32 * (WIDTH + GAP) + GAP) / 2.0;
    point(
        px((left + (index % columns) as f32 * (WIDTH + GAP)).round()),
        px(TOP + (index / columns) as f32 * (HEADER_HEIGHT + GAP)),
    )
}

impl ClickGui {
    /// The panels, from the lowest to the topmost.
    pub(super) fn panels(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let search = self.search.read(cx).value().trim().to_lowercase();
        let categories = self.categories();
        let mut shown: Vec<_> = categories
            .iter()
            .enumerate()
            .map(|(index, category)| {
                let place = place(
                    index,
                    categories.len(),
                    window.viewport_size().width.as_f32(),
                );
                (*category, place)
            })
            .collect();
        // The one that was moved last is on top.
        shown.sort_by_key(|(category, _)| self.moved.iter().position(|moved| moved == category));
        shown
            .into_iter()
            .filter_map(|(category, place)| self.panel(category, place, &search, window, cx))
            .collect()
    }

    fn panel(
        &self,
        category: Category,
        place: Point<Pixels>,
        search: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let palette = self.palette;
        let panel = self.panels.get(&category)?;
        // While something is searched for, the others fold up.
        let modules: Vec<_> = self
            .states
            .iter()
            .filter(|state| state.module.info().category == category)
            .map(|state| {
                let id = format!("found-{}", state.module.name());
                let is_found = search.is_empty() || state.matches(search);
                let found = self.motion.fold(&id, is_found, window);
                (state, id, found)
            })
            .collect();
        let opacity = modules.iter().map(|(.., found)| *found).fold(0.0, f32::max);
        if opacity <= 0.0 {
            return None;
        }

        // A part of the title has to stay within reach.
        let screen = window.viewport_size();
        let at = place + panel.offset;
        let left =
            at.x.clamp(px(60.0 - WIDTH), (screen.width - px(60.0)).max(px(0.0)));
        let top =
            at.y.clamp(px(0.0), (screen.height - px(HEADER_HEIGHT)).max(px(0.0)));
        let room = (screen.height - top - px(HEADER_HEIGHT + GAP)).max(px(120.0));

        // What was searched for shows even in a closed panel.
        let id = format!("panel-{category:?}");
        let is_open = panel.is_open || !search.is_empty();
        let shown = self.motion.fold(&id, is_open, window);
        let rows: Vec<_> = modules
            .into_iter()
            .filter(|(.., found)| shown > 0.0 && *found > 0.0)
            .map(|(state, id, found)| {
                // The gap below goes away with it.
                let row = div().pb_0p5().child(self.module(state, window, cx));
                self.motion.wrap(&id, found, row)
            })
            .collect();
        let body = (shown > 0.0).then(|| {
            let body = v_flex()
                .id(SharedString::from(format!("modules-{category:?}")))
                .w_full()
                .max_h(room)
                .overflow_y_scroll()
                .p_1p5()
                .pb_1()
                .children(rows);
            self.motion.wrap(&id, shown, body)
        });

        let is_moving = self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.is_moving && drag.category == category);
        let lifted = self
            .motion
            .switch(&format!("lifted-{category:?}"), is_moving, window);
        Some(
            v_flex()
                .id(SharedString::from(id))
                .absolute()
                .opacity(opacity.min(1.0))
                .left(left)
                .top(top)
                .w(px(WIDTH))
                // The panels below do not see the mouse.
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|gui, _, window, cx| {
                        // Leaves a text field, unless the click was on one.
                        if !window.default_prevented() {
                            gui.focus.focus(window, cx);
                        }
                    }),
                )
                .rounded(px(12.0))
                .border_1()
                .border_color(mix(palette.border, palette.accent.opacity(0.6), lifted))
                .bg(palette.window)
                .shadow(vec![BoxShadow {
                    color: hsla(0.0, 0.0, 0.0, 0.4 + 0.15 * lifted),
                    offset: point(px(0.0), px(8.0 + 10.0 * lifted)),
                    blur_radius: px(16.0 + 16.0 * lifted),
                    spread_radius: px(0.0),
                    inset: false,
                }])
                .child(self.header(category, point(left, top) - place, shown, window, cx))
                .children(body)
                .into_any_element(),
        )
    }

    fn header(
        &self,
        category: Category,
        offset: Point<Pixels>,
        shown: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = self.palette;
        let id = format!("header-{category:?}");
        let hovered = self.motion.hover(&id, window);
        h_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .w_full()
            .h(px(HEADER_HEIGHT - 1.0))
            .flex_none()
            .px_3()
            .gap_2p5()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |gui, event: &MouseDownEvent, _, cx| {
                    gui.moved.retain(|moved| *moved != category);
                    gui.moved.push(category);
                    gui.drag = Some(Drag {
                        category,
                        mouse: event.position,
                        offset,
                        is_moving: false,
                    });
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |gui, _, _, cx| gui.toggle_panel(category, cx)),
            )
            .child(
                Icon::empty()
                    .path(category_icon(category))
                    .size(px(16.0))
                    .text_color(palette.accent),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(category.name()),
            )
            .child(
                Icon::empty()
                    .path("icons/chevron-down.svg")
                    .size(px(16.0))
                    .text_color(mix(palette.muted, palette.text, hovered))
                    .rotate(radians(std::f32::consts::PI * shown)),
            )
    }

    pub(super) fn toggle_panel(&mut self, category: Category, cx: &mut Context<Self>) {
        if let Some(panel) = self.panels.get_mut(&category) {
            panel.is_open = !panel.is_open;
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::place;

    #[test]
    fn panels_are_in_the_middle() {
        assert_eq!(place(0, 1, 1920.0), point(px(844.0), px(84.0)));
        assert_eq!(place(0, 3, 1920.0), point(px(600.0), px(84.0)));
        assert_eq!(place(2, 3, 1920.0), point(px(1088.0), px(84.0)));
        // One does not fit next to the others.
        assert_eq!(place(2, 3, 520.0), point(px(22.0), px(138.0)));
    }
}
