//! The GUI itself: a panel for each category, from which its modules fold out, and from
//! these their settings.

mod editor;
mod fold;
mod module;
mod panel;
mod setting;
mod theme;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ::module::{Bind, Category, DynModule, ModuleManager};
use configuration::{Node, NodeValue};
use gpui::{
    Animation, AnimationExt, AppContext, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, Styled, Subscription, Task, Window, canvas, div, ease_out_quint, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Icon, Sizable, h_flex};

use crate::Look;
use crate::model::{self, Actions, ModuleState};
use crate::platform::Shared;
use editor::Editor;
use fold::Fold;
use panel::Panel;
use theme::Palette;

pub(crate) use theme::Assets;

/// The least room that is enough, in logical pixels.
pub(crate) const MIN_SIZE: (f32, f32) = (2.0 * panel::WIDTH, 400.0);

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

/// The mouse button is down on the title of a panel.
struct Drag {
    category: Category,
    /// Where the mouse was then.
    mouse: Point<Pixels>,
    /// Where the panel was.
    offset: Point<Pixels>,
    /// Until the mouse moves it may be a click.
    is_moving: bool,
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
    panels: HashMap<Category, Panel>,
    /// The panels that were moved, the last one at the end.
    moved: Vec<Category>,
    /// The settings of the modules, once they have been unfolded.
    folds: HashMap<&'static str, Fold>,
    /// The module that gets the next key.
    capturing: Option<&'static str>,
    search: Entity<InputState>,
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
            panels: HashMap::new(),
            moved: Vec::new(),
            folds: HashMap::new(),
            capturing: None,
            search,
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
            for category in self.categories() {
                self.panels.entry(category).or_default();
            }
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
            // They also show while they fold up.
            let fold = self.folds.get(state.module.name());
            if fold.is_none_or(|fold| !fold.is_open() && fold.shown() <= 0.0) {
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
        self.folds.entry(module).or_default().toggle();
        self.sync_editors(window, cx);
        cx.notify();
    }

    /// Those that have modules.
    fn categories(&self) -> Vec<Category> {
        let mut categories: Vec<_> = self
            .states
            .iter()
            .map(|state| state.module.info().category)
            .collect();
        categories.sort_unstable();
        categories.dedup();
        categories
    }

    /// The name of the client and the search field.
    fn bar(&self) -> impl IntoElement {
        let palette = self.palette;
        h_flex()
            .id("bar")
            .occlude()
            .h(px(44.0))
            .w(px(380.0))
            .px_2()
            .gap_2p5()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.window)
            .child(
                div()
                    .size(px(28.0))
                    .flex_none()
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
                div().flex_1().child(
                    Input::new(&self.search)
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
    }

    /// Follows the mouse over the whole window: the panel under it keeps its events from
    /// the elements below. Always there, as a click can end before the next frame.
    fn track_drag(cx: &Context<Self>) -> impl IntoElement + use<> {
        let gui = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event({
                    let gui = gui.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if phase.capture() {
                            gui.update(cx, |gui, cx| gui.drag(event, cx));
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        gui.update(cx, Self::drop);
                    }
                });
            },
        )
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        const CLICK: f32 = 4.0;
        let Some(drag) = &mut self.drag else {
            return;
        };
        if !event.dragging() {
            self.drag = None;
            return;
        }
        let by = event.position - drag.mouse;
        drag.is_moving |= by.x.abs().max(by.y.abs()) > px(CLICK);
        if drag.is_moving
            && let Some(panel) = self.panels.get_mut(&drag.category)
        {
            panel.offset = drag.offset + by;
            cx.notify();
        }
    }

    fn drop(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && !drag.is_moving
        {
            self.toggle_panel(drag.category, cx);
        }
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
            .child(Self::track_drag(cx))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .children(self.panels(window, cx))
                    .child(
                        h_flex()
                            .absolute()
                            .top(px(20.0))
                            .w_full()
                            .justify_center()
                            .child(self.bar()),
                    )
                    .with_animation(
                        ("open", self.opened),
                        Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                        |panels, shown| panels.opacity(shown).top(px(-12.0) * (1.0 - shown)),
                    ),
            )
            .into_any_element()
    }
}
