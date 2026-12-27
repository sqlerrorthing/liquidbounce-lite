//! The editor of the HUD: its elements get frames that are dragged around, the settings of
//! the one that was clicked show next to it, and others are added from a list.
//!
//! The HUD itself is drawn by [its own view](crate::hud), which tells where the elements are.
//! It has a scale of its own, so places are converted here.

use std::sync::atomic::Ordering;

use client::hud::{
    ComponentInfo, Elements, Grab, HorizontalAnchor, Moved, Placement, Rect, VerticalAnchor,
};
use client::modules::render::Hud;
use configuration::Node;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Bounds, BoxShadow, Context, Entity, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, hsla, point, px, relative,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Icon, Sizable, h_flex, v_flex};

use super::hint::hint;
use super::{ClickGui, button};
use crate::model::{ModuleState, title};
use crate::theme::mix;

/// The width of the box with the settings.
const SETTINGS_WIDTH: f32 = 250.0;
const CATALOG_WIDTH: f32 = 560.0;
/// Below the toolbar.
const TOP: f32 = 76.0;
const MARGIN: f32 = 12.0;

pub(super) struct HudEditor {
    pub(super) is_open: bool,
    /// The path of the element whose settings show.
    selected: Option<String>,
    held: Option<Held>,
    is_adding: bool,
    search: Entity<InputState>,
    _search_changes: Subscription,
}

/// The mouse button is down on an element.
struct Held {
    path: String,
    /// Where the mouse was then.
    mouse: Point<Pixels>,
    grab: Grab,
    /// The other elements, which it can stick to.
    others: Vec<Rect>,
    /// `None` until the mouse moves: it may be a click.
    moved: Option<Moved>,
}

impl HudEditor {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ClickGui>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search elements"));
        let search_changes = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            is_open: false,
            selected: None,
            held: None,
            is_adding: false,
            search,
            _search_changes: search_changes,
        }
    }

    fn is_moving(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.moved.is_some())
    }
}

/// The path of an element's settings within the module.
fn settings_path(element: &str) -> String {
    format!("elements.{element}")
}

impl ClickGui {
    fn hud_module(&self) -> Option<&ModuleState> {
        self.states.iter().find(|state| {
            let module = self.modules.get::<Hud>();
            module.is_some_and(|hud| hud.as_dyn().name() == state.module.name())
        })
    }

    /// Opens the editor. `None` if there is no HUD.
    pub(super) fn hud_button(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        self.hud_module()?;
        let hovered = self.motion.hover("edit-hud", window);
        let button = button("edit-hud", self.palette, hovered, cx)
            .absolute()
            .top_0()
            .left(relative(1.0))
            .ml_2()
            .child(self.button_icon("icons/layout-dashboard.svg", hovered))
            .child("HUD")
            .on_click(cx.listener(|gui, _, window, cx| gui.open_hud_editor(window, cx)));
        Some(hint(button, "Arrange the HUD", self.palette))
    }

    fn button_icon(&self, icon: &'static str, hovered: f32) -> impl IntoElement + use<> {
        let palette = self.palette;
        Icon::empty().path(icon).size(px(15.0)).text_color(mix(
            palette.faint,
            palette.accent,
            hovered,
        ))
    }

    fn open_hud_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hud) = self.hud_module() else {
            return;
        };
        // Without it there would be nothing to see.
        let module = hud.module.clone();
        self.actions.push(move || module.enable());
        self.close_dropdown(cx);
        self.hud_editor.is_open = true;
        self.shared.editing.store(true, Ordering::Relaxed);
        self.hud.update(cx, |hud, cx| hud.set_editing(true, cx));
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_hud_editor(&mut self, cx: &mut Context<Self>) {
        let editor = &mut self.hud_editor;
        editor.is_open = false;
        editor.is_adding = false;
        editor.selected = None;
        editor.held = None;
        self.shared.editing.store(false, Ordering::Relaxed);
        self.hud.update(cx, |hud, cx| hud.set_editing(false, cx));
        cx.notify();
    }

    /// The HUD shows something else.
    pub(super) fn hud_changed(&self, cx: &mut Context<Self>) {
        if self.hud_editor.is_open {
            cx.notify();
        }
    }

    /// Has the game's thread change the elements.
    fn change_elements(
        &self,
        change: impl FnOnce(&mut Elements) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.hud.update(cx, |hud, cx| hud.release(cx));
        if let Some(hud) = self.modules.get::<Hud>() {
            self.actions.push(move || {
                hud.with(|hud| change(&mut hud.elements));
            });
        }
    }

    /// The settings of the selected element, with their path within the module.
    pub(super) fn element_settings(&self) -> Option<(&ModuleState, String, Vec<Node>)> {
        let path = self.hud_editor.selected.as_ref()?;
        let module = self.hud_module()?;
        let path = settings_path(path);
        let mut parts = path.split('.');
        let first = parts.next()?;
        let mut value = &find(&module.settings, first)?.value;
        for part in parts {
            value = match value {
                configuration::NodeValue::List { items } => {
                    items.get(part.parse::<usize>().ok()?)?
                }
                value => &find(value.fields(), part)?.value,
            };
        }
        // The place is changed with the mouse.
        let settings = value.fields().iter();
        let settings = settings.filter(|node| node.name != "placement").cloned();
        Some((module, path, settings.collect()))
    }

    fn select_element(
        &mut self,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.hud_editor.selected != path {
            self.close_dropdown(cx);
            self.hud_editor.selected = path;
            // A text field of the last one is gone, and keys with it.
            self.focus.focus(window, cx);
            self.sync_editors(window, cx);
        }
        cx.notify();
    }

    fn remove_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.hud_editor.selected.clone() {
            self.select_element(None, window, cx);
            self.change_elements(move |elements| elements.remove(&path), cx);
        }
    }

    /// Returns whether the key did something.
    pub(super) fn hud_editor_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.hud_editor.is_open {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            let is_used = self.hud_editor.is_adding || self.hud_editor.selected.is_some();
            self.hud_editor.is_adding = false;
            self.select_element(None, window, cx);
            self.focus.focus(window, cx);
            return is_used;
        }
        // Not while something is typed.
        let Some(path) = self.hud_editor.selected.clone() else {
            return false;
        };
        if !self.focus.is_focused(window) {
            return false;
        }
        let step = if event.keystroke.modifiers.shift {
            10
        } else {
            1
        };
        let by = match key {
            "delete" | "backspace" => {
                self.remove_selected(window, cx);
                return true;
            }
            "left" => (-step, 0),
            "right" => (step, 0),
            "up" => (0, -step),
            "down" => (0, step),
            _ => return false,
        };
        self.change_elements(
            move |elements| {
                if let Some(element) = elements.element_mut(&path) {
                    element.placement.shift(by);
                }
            },
            cx,
        );
        true
    }

    /// How many logical pixels of this view are one of the HUD.
    fn hud_ratio(&self, window: &Window, cx: &Context<Self>) -> f32 {
        let places = self.hud.read(cx).places.read(cx);
        if places.scale > 0.0 {
            places.scale / window.scale_factor()
        } else {
            1.0
        }
    }

    fn hold_element(
        &mut self,
        path: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ratio = self.hud_ratio(window, cx);
        let hud = self.hud.read(cx);
        let places = hud.places.read(cx);
        let (Some(place), Some(state)) = (places.elements.get(path), hud.state()) else {
            return;
        };
        let others = places.elements.iter().filter(|(other, _)| *other != path);
        let held = Held {
            path: path.to_owned(),
            mouse: event.position,
            // It comes to the front.
            grab: Grab::new(
                vector(event.position, ratio),
                rect(place),
                state.elements.next_layer(),
            ),
            others: others.map(|(_, place)| rect(place)).collect(),
            moved: None,
        };
        self.hud_editor.held = Some(held);
        self.hud_editor.is_adding = false;
        self.select_element(Some(path.to_owned()), window, cx);
    }

    pub(super) fn drag_element(
        &mut self,
        event: &MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        const CLICK: f32 = 3.0;
        let ratio = self.hud_ratio(window, cx);
        let Some(held) = &mut self.hud_editor.held else {
            return;
        };
        if !event.dragging() {
            self.drop_element(cx);
            return;
        }
        let by = event.position - held.mouse;
        if held.moved.is_none() && by.x.abs().max(by.y.abs()) <= px(CLICK) {
            return;
        }
        let screen = window.viewport_size();
        let moved = held.grab.moved(
            vector(event.position, ratio),
            vector(point(screen.width, screen.height), ratio),
            &held.others,
            event.modifiers.shift,
        );
        held.moved = Some(moved);
        let path = held.path.clone();
        self.hud
            .update(cx, |hud, cx| hud.hold(path, moved.placement, cx));
        cx.notify();
    }

    pub(super) fn drop_element(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.hud_editor.held.take() else {
            return;
        };
        if let Some(moved) = held.moved {
            let path = held.path.clone();
            self.change_elements(
                move |elements| {
                    if let Some(element) = elements.element_mut(&path) {
                        element.placement = moved.placement;
                    }
                },
                cx,
            );
            self.hud
                .update(cx, |hud, cx| hud.drop_at(held.path, moved.placement, cx));
        }
        cx.notify();
    }

    pub(super) fn hud_editor(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let ratio = self.hud_ratio(window, cx);
        let hud = self.hud.read(cx);
        let places = hud.places.read(cx);
        let shown = hud.state().map_or_else(Vec::new, |state| {
            let shown = state.elements.shown().into_iter();
            shown
                .filter_map(|element| {
                    let place = places.elements.get(&element.path)?;
                    let place = Bounds::new(
                        point(place.origin.x * ratio, place.origin.y * ratio),
                        place.size.map(|side| side * ratio),
                    );
                    Some((element.path, element.element.info, place))
                })
                .collect()
        });
        let is_empty = shown.is_empty();
        let selected = self.hud_editor.selected.as_ref();
        let selected = shown.iter().find(|(path, ..)| Some(path) == selected);
        let settings = selected.filter(|_| !self.hud_editor.is_moving());
        let settings = settings
            .map(|(path, component, place)| self.element_box(path, component, *place, window, cx));
        let frames: Vec<_> = shown
            .iter()
            .map(|(path, component, place)| self.frame(path, component, *place, window, cx))
            .collect();
        let held = self.hud_editor.held.as_ref();
        let moved = held.and_then(|held| held.moved.map(|moved| (held, moved)));
        let lines = moved.map(|(held, moved)| self.guides(held, &moved, ratio));
        div()
            .id("hud-editor")
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|gui, _, window, cx| {
                    gui.focus.focus(window, cx);
                    gui.hud_editor.is_adding = false;
                    gui.select_element(None, window, cx);
                }),
            )
            .children(lines)
            .children(frames)
            .children(settings)
            .child(self.toolbar(window, cx))
            .children(self.catalog(window, cx))
            .when(is_empty, |editor| {
                editor.child(
                    h_flex()
                        .absolute()
                        .size_full()
                        .justify_center()
                        .text_color(self.palette.muted)
                        .child("The HUD is empty"),
                )
            })
            .into_any_element()
    }

    /// What shows where the held element goes: the part of the screen it belongs to, and
    /// the lines it sticks to.
    #[allow(clippy::cast_precision_loss)]
    fn guides(&self, held: &Held, moved: &Moved, ratio: f32) -> AnyElement {
        let palette = self.palette;
        let third = relative(1.0 / 3.0);
        let [column, row] = moved.zone.map(|zone| relative(zone as f32 / 3.0));
        let zone = div()
            .absolute()
            .left(column)
            .top(row)
            .w(third)
            .h(third)
            .bg(palette.accent.opacity(0.07))
            .border_1()
            .border_color(palette.accent.opacity(0.35));
        let thirds = [1.0, 2.0].map(|at| relative(at / 3.0));
        let faint = hsla(0.0, 0.0, 1.0, 0.1);
        let columns = thirds.map(|at| div().absolute().left(at).top_0().w_px().h_full().bg(faint));
        let rows = thirds.map(|at| div().absolute().top(at).left_0().h_px().w_full().bg(faint));
        let line = || div().absolute().bg(palette.accent);
        let [across, down] = moved.guides;
        let across = across.map(|at| line().left(px(at * ratio)).top_0().w_px().h_full());
        let down = down.map(|at| line().top(px(at * ratio)).left_0().h_px().w_full());
        let references = moved.references.iter().flatten().filter_map(|index| {
            let other = held.others.get(*index)?;
            let (at, size) = (other.position * ratio, other.size * ratio);
            Some(
                div()
                    .absolute()
                    .left(px(at.x))
                    .top(px(at.y))
                    .w(px(size.x))
                    .h(px(size.y))
                    .border_1()
                    .border_dashed()
                    .border_color(palette.accent),
            )
        });
        div()
            .absolute()
            .size_full()
            .children(columns)
            .children(rows)
            .child(zone)
            .children(across)
            .children(down)
            .children(references)
            .into_any_element()
    }

    /// The frame around an element, to hold it by.
    fn frame(
        &self,
        path: &str,
        component: &ComponentInfo,
        place: Bounds<Pixels>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        const ROOM: Pixels = px(3.0);
        let palette = self.palette;
        let id = format!("frame-{path}");
        let hovered = self.motion.hover(&id, window);
        let is_selected = self.hud_editor.selected.as_deref() == Some(path);
        let selected = self
            .motion
            .switch(&format!("selected-{path}"), is_selected, window);
        let held = self.hud_editor.held.as_ref();
        let moved = held.filter(|held| held.path == path);
        let moved = moved.and_then(|held| held.moved);
        // One that is held says where it is.
        let label = moved.map_or_else(|| title(component.name), |moved| describe(moved.placement));
        let shows = hovered.max(selected);
        // Above it, or below where there is no room.
        let is_low = place.origin.y < px(26.0);
        let label = div()
            .absolute()
            .left(px(-1.0))
            .when(is_low, |label| label.top(relative(1.0)).mt_1())
            .when(!is_low, |label| label.bottom(relative(1.0)).mb_1())
            .when(
                place.right() > window.viewport_size().width - px(90.0),
                |label| label.left_auto().right(px(-1.0)),
            )
            .px_1p5()
            .rounded(px(4.0))
            .bg(palette.accent)
            .text_color(palette.on_accent())
            .text_size(px(11.0))
            .line_height(px(17.0))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .opacity(shows)
            .child(label);
        let hold = {
            let path = path.to_owned();
            cx.listener(move |gui, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                gui.focus.focus(window, cx);
                gui.hold_element(&path, event, window, cx);
            })
        };
        let idle = hsla(0.0, 0.0, 1.0, 0.22);
        div()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .absolute()
            .left(place.origin.x - ROOM)
            .top(place.origin.y - ROOM)
            .w(place.size.width + ROOM * 2.0)
            .h(place.size.height + ROOM * 2.0)
            .occlude()
            .rounded(px(6.0))
            .border_1()
            .border_color(mix(
                mix(idle, palette.accent.opacity(0.8), hovered),
                palette.accent,
                selected,
            ))
            .bg(palette.accent.opacity(0.05 * hovered + 0.08 * selected))
            .map(|frame| {
                if moved.is_some() {
                    frame.cursor_grabbing()
                } else {
                    frame.cursor_grab()
                }
            })
            .on_mouse_down(MouseButton::Left, hold)
            .when(shows > 0.0, |frame| frame.child(label))
            .into_any_element()
    }

    /// The settings of the selected element, next to it.
    fn element_box(
        &self,
        path: &str,
        component: &ComponentInfo,
        place: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let screen = window.viewport_size();
        let (width, margin) = (px(SETTINGS_WIDTH), px(MARGIN));
        let right = place.right() + margin;
        let left = if right + width + margin <= screen.width {
            right
        } else {
            (place.left() - margin - width).max(margin)
        };
        let shown = self.motion.appear(&format!("box-{path}"), true, window);
        let settings = self.element_settings();
        let settings = settings.map_or_else(Vec::new, |(module, path, nodes)| {
            self.settings(&module.module, &path, &nodes, window, cx)
        });
        let action = |id: &'static str, icon: &'static str, says: &'static str| {
            let hovered = self.motion.hover(id, window);
            let action = div()
                .id(id)
                .on_hover(Self::hovering(id.into(), cx))
                .flex_none()
                .p(px(5.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .bg(mix(palette.control.opacity(0.0), palette.control, hovered))
                .child(Icon::empty().path(icon).size(px(14.0)).text_color(mix(
                    palette.muted,
                    palette.text,
                    hovered,
                )));
            hint(action, says, palette)
        };
        let reset = {
            let path = path.to_owned();
            cx.listener(move |gui, _, _, cx| {
                let path = path.clone();
                gui.change_elements(move |elements| elements.reset(&path), cx);
            })
        };
        let remove = cx.listener(|gui, _, window, cx| gui.remove_selected(window, cx));
        let header = h_flex()
            .w_full()
            .flex_none()
            .h(px(42.0))
            .pl_3()
            .pr_1p5()
            .gap_0p5()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title(component.name)),
            )
            .child(
                action(
                    "reset-element",
                    "icons/rotate-ccw.svg",
                    "Reset place and settings",
                )
                .on_click(reset),
            )
            .child(action("remove-element", "icons/trash.svg", "Remove").on_click(remove));
        let has_settings = !settings.is_empty();
        // It grows away from the closer edge.
        let is_low = place.center().y > screen.height / 2.0;
        let room = if is_low {
            place.bottom().min(screen.height - margin) - px(TOP)
        } else {
            screen.height - place.top().max(px(TOP)) - margin
        };
        v_flex()
            .id("element-box")
            .absolute()
            .left(left)
            .when(is_low, |it| {
                it.bottom((screen.height - place.bottom()).max(margin))
            })
            .when(!is_low, |it| it.top(place.top().max(px(TOP))))
            .w(width)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|gui, _, window, cx| {
                    cx.stop_propagation();
                    // Leaves a text field, unless the click was on one.
                    if !window.default_prevented() {
                        gui.focus.focus(window, cx);
                    }
                }),
            )
            .opacity(shown.min(1.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.window)
            .shadow(shadow())
            .child(header)
            .when(has_settings, |it| {
                it.child(
                    v_flex()
                        .id("element-settings")
                        .w_full()
                        .max_h((room - px(44.0)).max(px(80.0)))
                        .overflow_y_scroll()
                        .px_3()
                        .pb_2()
                        .children(settings),
                )
            })
            .into_any_element()
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette;
        let back = self.motion.hover("back", window);
        let add = self.motion.hover("add-element", window);
        let adding = self
            .motion
            .switch("adding", self.hud_editor.is_adding, window);
        let moving = self
            .motion
            .switch("moving", self.hud_editor.is_moving(), window);
        h_flex()
            .absolute()
            .top(px(20.0))
            .w_full()
            .justify_center()
            .gap_2()
            // Out of the way of what is dragged.
            .opacity(1.0 - 0.7 * moving)
            .child(
                button("back", palette, back, cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.button_icon("icons/arrow-left.svg", back))
                    .child("Modules")
                    .on_click(cx.listener(|gui, _, _, cx| gui.close_hud_editor(cx))),
            )
            .child(
                button("add-element", palette, add.max(adding), cx)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.button_icon("icons/plus.svg", add.max(adding)))
                    .child("Add element")
                    .on_click(cx.listener(|gui, _, window, cx| {
                        let editor = &mut gui.hud_editor;
                        editor.is_adding = !editor.is_adding;
                        if editor.is_adding {
                            let search = editor.search.clone();
                            gui.select_element(None, window, cx);
                            search.update(cx, |search, cx| search.set_value("", window, cx));
                            search.focus_handle(cx).focus(window, cx);
                        }
                        cx.notify();
                    })),
            )
    }

    /// The elements that can be added.
    fn catalog(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = self.palette;
        let shown = self
            .motion
            .fold("catalog", self.hud_editor.is_adding, window);
        // Its field has the focus from the first frame on, and would lose it if it were not there.
        if shown <= 0.0 && !self.hud_editor.is_adding {
            return None;
        }
        let search = self
            .hud_editor
            .search
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&search);
        let found = ComponentInfo::all().into_iter().filter(|component| {
            has(component.name) || has(&title(component.name)) || has(component.description)
        });
        let elements = self.hud.read(cx).state().map(|state| &state.elements);
        let found: Vec<_> = found
            .map(|component| {
                (
                    component,
                    elements.is_some_and(|elements| elements.can_add(component)),
                )
            })
            .collect();
        let cards = found
            .iter()
            .map(|(component, can_add)| self.catalog_card(component, *can_add, window, cx));
        let cards: Vec<_> = cards.collect();
        let is_empty = cards.is_empty();
        let screen = window.viewport_size();
        let width = px(CATALOG_WIDTH).min(screen.width - px(2.0 * MARGIN));
        let catalog = v_flex()
            .id("catalog")
            .absolute()
            .top(px(TOP) - px(8.0) * (1.0 - shown))
            .left((screen.width - width) / 2.0)
            .w(width)
            .max_h(screen.height - px(TOP + MARGIN))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .opacity(shown.min(1.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.window)
            .shadow(shadow())
            .child(
                div()
                    .flex_none()
                    .p_2()
                    .border_b_1()
                    .border_color(palette.border)
                    .child(
                        Input::new(&self.hud_editor.search)
                            .small()
                            .appearance(false)
                            .cleanable(true)
                            .prefix(
                                Icon::empty()
                                    .path("icons/search.svg")
                                    .size(px(14.0))
                                    .text_color(palette.faint),
                            ),
                    ),
            )
            .child(
                div()
                    .id("catalog-cards")
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1()
                    .children(cards)
                    .when(is_empty, |cards| {
                        cards.child(
                            div()
                                .p_3()
                                .text_size(px(13.0))
                                .text_color(palette.faint)
                                .child("Nothing found"),
                        )
                    }),
            );
        Some(catalog.into_any_element())
    }

    fn catalog_card(
        &self,
        component: &'static ComponentInfo,
        can_add: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let palette = self.palette;
        let id = format!("add-{}", component.name);
        let hovered = self.motion.hover(&id, window);
        let hovered = if can_add { hovered } else { 0.0 };
        let card = v_flex()
            .id(SharedString::from(id.clone()))
            .on_hover(Self::hovering(id, cx))
            .w_full()
            .h(px(64.0))
            .px_2p5()
            .py_2()
            .gap_0p5()
            .rounded(px(8.0))
            .bg(mix(palette.card, palette.control_hover, hovered))
            .when(!can_add, |card| card.opacity(0.4))
            .child(
                h_flex()
                    .justify_between()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title(component.name))
                    .child(if can_add {
                        self.button_icon("icons/plus.svg", hovered)
                    } else {
                        self.button_icon("icons/check.svg", 1.0)
                    }),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(14.0))
                    .text_color(palette.muted)
                    .line_clamp(2)
                    .child(component.description),
            )
            .when(can_add, |card| {
                card.cursor_pointer()
                    .on_click(cx.listener(move |gui, _, window, cx| {
                        gui.change_elements(move |elements| elements.add(component), cx);
                        gui.hud_editor.is_adding = false;
                        gui.focus.focus(window, cx);
                        cx.notify();
                    }))
            });
        div().w(relative(0.5)).p_1().child(card).into_any_element()
    }
}

fn find<'a>(nodes: &'a [Node], name: &str) -> Option<&'a Node> {
    nodes.iter().find(|node| node.name == name)
}

/// From this view to the HUD.
fn vector(at: Point<Pixels>, ratio: f32) -> client::Vec2 {
    client::Vec2::new(at.x.as_f32(), at.y.as_f32()) / ratio
}

fn rect(bounds: &Bounds<Pixels>) -> Rect {
    Rect {
        position: vector(bounds.origin, 1.0),
        size: client::Vec2::new(bounds.size.width.as_f32(), bounds.size.height.as_f32()),
    }
}

fn describe(placement: Placement) -> String {
    let horizontal = match placement.horizontal {
        HorizontalAnchor::Left => "Left",
        HorizontalAnchor::Right => "Right",
        HorizontalAnchor::Center | HorizontalAnchor::CenterTranslated => "Center",
    };
    let vertical = match placement.vertical {
        VerticalAnchor::Top => "Top",
        VerticalAnchor::Bottom => "Bottom",
        VerticalAnchor::Center | VerticalAnchor::CenterTranslated => "Center",
    };
    let (x, y) = (placement.horizontal_offset, placement.vertical_offset);
    format!("{horizontal} {x}  ·  {vertical} {y}")
}

fn shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0.0, 0.0, 0.0, 0.45),
        offset: point(px(0.0), px(8.0)),
        blur_radius: px(18.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}
