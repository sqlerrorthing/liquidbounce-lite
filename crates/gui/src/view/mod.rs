//! The GUI itself: a window with the categories on the left and their modules, with
//! settings that fold out, on the right.

mod card;
mod editor;
mod setting;
mod theme;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use configuration::{Node, NodeValue};
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, AppContext, BoxShadow, Context, Entity, FocusHandle,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Task, Window, div, ease_out_quint, hsla, point, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::{Bind, Category, DynModule, ModuleManager};

use crate::Look;
use crate::model::{self, Actions, ModuleState};
use crate::platform::Shared;
use editor::Editor;
use theme::{Palette, category_icon};

pub(crate) use theme::Assets;

/// The window's size, in logical pixels.
pub(crate) const WIDTH: f32 = 920.0;
pub(crate) const HEIGHT: f32 = 580.0;
const SIDEBAR_WIDTH: f32 = 208.0;
const TITLE_HEIGHT: f32 = 60.0;

/// How often to look whether something else has changed a module.
const REFRESH_INTERVAL: Duration = Duration::from_millis(200);

/// What the game's thread asks of the GUI.
pub(crate) enum Command {
    Open,
    Close,
    Look(Look),
    /// The changes made in the GUI have been applied.
    Applied,
    /// A key was pressed while [`Shared::capturing`].
    Bind(Bind),
    /// The same, but the bind stays.
    KeepBind,
}

/// Where the window was when the mouse button went down on its title.
struct Drag {
    mouse: Point<Pixels>,
    offset: Point<Pixels>,
}

pub(crate) struct ClickGui {
    modules: ModuleManager,
    /// The module that opens this GUI.
    own: Arc<dyn DynModule>,
    actions: Actions,
    shared: Arc<Shared>,
    palette: Palette,
    states: Vec<ModuleState>,
    /// By module and path, for the unfolded settings.
    editors: HashMap<(&'static str, String), Editor>,
    /// The fields to type new items of lists in.
    adding: HashMap<(&'static str, String), Entity<InputState>>,
    /// `None` shows all modules.
    category: Option<Category>,
    expanded: HashSet<&'static str>,
    /// The module that gets the next key.
    capturing: Option<&'static str>,
    search: Entity<InputState>,
    /// From the middle of the screen.
    offset: Point<Pixels>,
    drag: Option<Drag>,
    focus: FocusHandle,
    /// Counts up, as each time is an animation of its own.
    opened: usize,
    /// Runs while the GUI is open.
    refreshing: Option<Task<()>>,
    _search_changes: Subscription,
}

impl ClickGui {
    pub(crate) fn new(
        modules: ModuleManager,
        own: Arc<dyn DynModule>,
        actions: Actions,
        shared: Arc<Shared>,
        look: Look,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let palette = Palette::new(look.accent);
        palette.apply(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search modules"));
        let search_changes = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            modules,
            own,
            actions,
            shared,
            palette,
            states: Vec::new(),
            editors: HashMap::new(),
            adding: HashMap::new(),
            category: None,
            expanded: HashSet::new(),
            capturing: None,
            search,
            offset: Point::default(),
            drag: None,
            focus: cx.focus_handle(),
            opened: 0,
            refreshing: None,
            _search_changes: search_changes,
        }
    }

    pub(crate) fn handle(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Open => self.open(window, cx),
            Command::Close => {
                self.refreshing = None;
                self.drag = None;
                self.capture(None);
                window.blur(cx);
            }
            Command::Look(look) => {
                self.palette = Palette::new(look.accent);
                self.palette.apply(cx);
            }
            Command::Applied => self.refresh(window, cx),
            Command::Bind(bind) => {
                if let Some(state) = self
                    .states
                    .iter()
                    .find(|state| Some(state.module.name()) == self.capturing)
                {
                    let module = state.module.clone();
                    let bind = bind.with_action(state.bind.action);
                    self.actions.push(move || module.set_bind(bind));
                }
                self.capture(None);
            }
            Command::KeepBind => self.capture(None),
        }
        cx.notify();
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opened += 1;
        self.refresh(window, cx);
        self.focus.focus(window, cx);
        self.refreshing = Some(cx.spawn_in(window, async move |gui, cx| {
            loop {
                cx.background_executor().timer(REFRESH_INTERVAL).await;
                let refreshed = gui.update_in(cx, |gui, window, cx| gui.refresh(window, cx));
                if refreshed.is_err() {
                    break;
                }
            }
        }));
    }

    /// Looks at the modules again.
    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What is still waiting would jump back for a moment.
        if !self.actions.is_done() {
            return;
        }
        let states = model::read(&self.modules);
        if states != self.states {
            self.states = states;
            cx.notify();
        }
        self.sync_editors(window, cx);
    }

    /// Makes the controls of the unfolded settings, and gives them the modules' values.
    fn sync_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut editors = std::mem::take(&mut self.editors);
        let mut adding = std::mem::take(&mut self.adding);
        let mut kept = HashMap::new();
        for state in &self.states {
            if !self.expanded.contains(state.module.name()) {
                continue;
            }
            visit(&state.settings, "", &mut |path, node| {
                let key = (state.module.name(), path.to_owned());
                if matches!(node.value, NodeValue::List { .. }) {
                    let field = adding.remove(&key).unwrap_or_else(|| {
                        cx.new(|cx| InputState::new(window, cx).placeholder("Add"))
                    });
                    self.adding.insert(key, field);
                    return;
                }
                let editor = match editors.remove(&key) {
                    Some(mut editor) => {
                        editor.sync(node, window, cx);
                        Some(editor)
                    }
                    None => Editor::new(&state.module, path, node, &self.actions, window, cx),
                };
                if let Some(editor) = editor {
                    kept.insert(key, editor);
                }
            });
        }
        self.editors = kept;
    }

    /// Closes the GUI, by disabling its module.
    fn close(&self) {
        let own = self.own.clone();
        self.actions.push(move || own.disable());
    }

    /// Lets the next key go to `module`'s bind.
    fn capture(&mut self, module: Option<&'static str>) {
        self.capturing = module;
        self.shared
            .capturing
            .store(module.is_some(), Ordering::Relaxed);
    }

    fn toggle(&self, module: &Arc<dyn DynModule>) {
        if !module.info().not_activatable {
            let module = module.clone();
            self.actions.push(move || module.toggle());
        }
    }

    fn expand(&mut self, module: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.expanded.remove(module) {
            self.expanded.insert(module);
        }
        self.sync_editors(window, cx);
        cx.notify();
    }

    /// The modules to show: those of the category, or everywhere while searching.
    fn shown(&self, cx: &Context<Self>) -> (SharedString, Vec<&ModuleState>) {
        let search = self.search.read(cx).value().trim().to_lowercase();
        if !search.is_empty() {
            let found = self.states.iter().filter(|state| state.matches(&search));
            return ("Search results".into(), found.collect());
        }
        let shown = self.states.iter().filter(|state| {
            self.category
                .is_none_or(|category| state.module.info().category == category)
        });
        let title = self.category.map_or("All modules", Category::name);
        (title.into(), shown.collect())
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let mut categories: Vec<_> = Category::ALL.into();
        for state in &self.states {
            let category = state.module.info().category;
            if !categories.contains(&category) {
                categories.push(category);
            }
        }
        let enabled = self.states.iter().filter(|state| state.enabled).count();
        v_flex()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_none()
            .bg(palette.sidebar)
            .rounded_l(px(14.0))
            .border_r_1()
            .border_color(palette.border)
            .child(
                h_flex()
                    .id("brand")
                    .h(px(TITLE_HEIGHT))
                    .px_4()
                    .gap_2p5()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::start_drag))
                    .child(
                        div()
                            .size(px(26.0))
                            .rounded(px(8.0))
                            .bg(palette.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(palette.on_accent())
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("LB"),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("LiquidBounce"),
                    )
                    .child(div().text_xs().text_color(palette.faint).child("lite")),
            )
            .child(
                v_flex()
                    .id("categories")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2p5()
                    .gap_0p5()
                    .child(self.category_row(None, cx))
                    .child(div().h(px(1.0)).mx_2().my_1p5().bg(palette.border))
                    .children(
                        categories
                            .into_iter()
                            .map(|category| self.category_row(Some(category), cx)),
                    ),
            )
            .child(
                h_flex()
                    .px_5()
                    .h(px(44.0))
                    .text_xs()
                    .text_color(palette.faint)
                    .child(format!("{enabled} of {} enabled", self.states.len())),
            )
    }

    fn category_row(
        &self,
        category: Option<Category>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = self.palette;
        let is_searching = !self.search.read(cx).value().trim().is_empty();
        let selected = !is_searching && self.category == category;
        let count = self
            .states
            .iter()
            .filter(|state| category.is_none_or(|it| state.module.info().category == it))
            .count();
        let name = category.map_or("All modules", Category::name);
        h_flex()
            .id(SharedString::from(format!("category-{name}")))
            .h(px(34.0))
            .flex_none()
            .px_2p5()
            .gap_2p5()
            .rounded(px(8.0))
            .cursor_pointer()
            .text_color(match (selected, count) {
                (true, _) => palette.text,
                (_, 0) => palette.faint,
                _ => palette.muted,
            })
            .when(selected, |row| row.bg(palette.accent.opacity(0.18)))
            .when(!selected, |row| row.hover(|row| row.bg(palette.card_hover)))
            .on_click(cx.listener(move |gui, _, window, cx| {
                gui.category = category;
                gui.search
                    .update(cx, |search, cx| search.set_value("", window, cx));
                cx.notify();
            }))
            .child(
                Icon::empty()
                    .path(category_icon(category))
                    .size(px(16.0))
                    .when(selected, |icon| icon.text_color(palette.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(name),
            )
            .when(count > 0, |row| {
                row.child(
                    div()
                        .text_xs()
                        .text_color(palette.faint)
                        .child(count.to_string()),
                )
            })
    }

    fn content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let (title, shown) = self.shown(cx);
        let count = shown.len();
        // Each page scrolls on its own.
        let id = SharedString::from(format!("modules-{title}"));
        let cards: Vec<AnyElement> = shown.iter().map(|state| self.card(state, cx)).collect();
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                h_flex()
                    .id("title")
                    .h(px(TITLE_HEIGHT))
                    .flex_none()
                    .px_5()
                    .gap_2()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::start_drag))
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(palette.faint)
                            .child(count.to_string()),
                    )
                    .child(div().flex_1())
                    .child(
                        // The title around it would be dragged.
                        div()
                            .w(px(230.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(
                                Input::new(&self.search).small().cleanable(true).prefix(
                                    Icon::empty()
                                        .path("icons/search.svg")
                                        .size(px(14.0))
                                        .text_color(palette.faint),
                                ),
                            ),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    v_flex()
                        .id(id)
                        .size_full()
                        .px_5()
                        .pb_5()
                        .gap_2()
                        .children(cards)
                        .when(count == 0, |list| list.child(self.nothing()))
                        .overflow_y_scrollbar(),
                ),
            )
    }

    fn nothing(&self) -> impl IntoElement {
        v_flex()
            .w_full()
            .h(px(360.0))
            .items_center()
            .justify_center()
            .gap_3()
            .text_color(self.palette.faint)
            .child(
                Icon::empty()
                    .path(category_icon(self.category))
                    .size(px(32.0)),
            )
            .child(div().text_size(px(13.0)).child("No modules here"))
    }

    fn start_drag(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Leaves a text field.
        self.focus.focus(window, cx);
        self.drag = Some(Drag {
            mouse: event.position,
            offset: self.offset,
        });
    }

    fn drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &self.drag else {
            return;
        };
        if !event.dragging() {
            self.drag = None;
            return;
        }
        // Some of the title has to stay within reach.
        let screen = window.viewport_size();
        let reach = |screen: Pixels, size: f32, kept: f32| (screen + px(size)) / 2.0 - px(kept);
        let x = reach(screen.width, WIDTH, 120.0);
        let bottom = reach(screen.height, HEIGHT, TITLE_HEIGHT);
        let top = ((screen.height - px(HEIGHT)) / 2.0).max(px(0.0));
        let to = drag.offset + event.position - drag.mouse;
        self.offset = point(to.x.clamp(-x, x), to.y.clamp(-top, bottom));
        cx.notify();
    }
}

/// Calls `f` for every setting that shows, with its dotted path.
fn visit(nodes: &[Node], prefix: &str, f: &mut impl FnMut(&str, &Node)) {
    for node in nodes.iter().filter(|node| node.visible) {
        let path = join(prefix, &node.name);
        f(&path, node);
        visit(node.value.fields(), &path, f);
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}

impl Render for ClickGui {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        if self.refreshing.is_none() {
            // Closed: an empty picture.
            return div().into_any_element();
        }
        let screen = window.viewport_size();
        let left = (screen.width - px(WIDTH)) / 2.0 + self.offset.x;
        let top = (screen.height - px(HEIGHT)) / 2.0 + self.offset.y;
        div()
            .id("click-gui")
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .text_color(palette.text)
            .text_size(px(14.0))
            .bg(palette.backdrop)
            .on_key_down(cx.listener(|gui, event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" {
                    gui.close();
                }
            }))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|gui, _, _, _| gui.drag = None),
            )
            .child(
                h_flex()
                    .id("window")
                    .absolute()
                    .left(left)
                    .top(top)
                    .w(px(WIDTH))
                    .h(px(HEIGHT))
                    .items_start()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(palette.border)
                    .bg(palette.window)
                    .shadow(vec![BoxShadow {
                        color: hsla(0.0, 0.0, 0.0, 0.5),
                        offset: point(px(0.0), px(12.0)),
                        blur_radius: px(24.0),
                        spread_radius: px(0.0),
                        inset: false,
                    }])
                    .child(self.sidebar(cx))
                    .child(self.content(cx))
                    .with_animation(
                        ("open", self.opened),
                        Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                        move |window, shown| {
                            window.opacity(shown).top(top + px(16.0) * (1.0 - shown))
                        },
                    ),
            )
            .into_any_element()
    }
}
