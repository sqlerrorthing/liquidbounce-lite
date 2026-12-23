//! The GUI itself: a panel for each category, from which its modules fold out, and from
//! these their settings.

mod choice;
mod editor;
mod hint;
mod hud_editor;
mod module;
mod number;
mod panel;
mod setting;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use ::module::{Bind, Category, DynModule, ModuleManager};
use configuration::{Node, NodeValue};
use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point,
    Render, ScrollEvent, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription,
    Task, Window, canvas, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Icon, Sizable, h_flex};

use crate::Look;
use crate::hud::HudModel;
use crate::model::{self, Actions, ModuleState};
use crate::motion::Motion;
use crate::platform::Shared;
use crate::theme::{Palette, mix};
use choice::Dropdown;
use editor::Editor;
use hud_editor::HudEditor;
use number::Typing;
use panel::Panel;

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
    hud: Entity<HudModel>,
    palette: Palette,
    states: Vec<ModuleState>,
    /// By module and path, for the unfolded settings.
    editors: HashMap<(&'static str, String), Editor>,
    /// The fields to type new items of lists in.
    adding: HashMap<(&'static str, String), Entity<InputState>>,
    panels: HashMap<Category, Panel>,
    /// The panels that were moved, the last one at the end.
    moved: Vec<Category>,
    /// The modules whose settings show.
    unfolded: HashSet<&'static str>,
    /// The names of the groups of settings that are folded up.
    folded: HashSet<String>,
    dropdown: Option<Dropdown>,
    typing: Option<Typing>,
    motion: Motion,
    /// The module that gets the next key.
    capturing: Option<&'static str>,
    search: Entity<InputState>,
    drag: Option<Drag>,
    hud_editor: HudEditor,
    focus: FocusHandle,
    /// Runs while the GUI is open.
    refreshing: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl ClickGui {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        modules: ModuleManager,
        own: Arc<dyn DynModule>,
        actions: Actions,
        shared: Arc<Shared>,
        hud: Entity<HudModel>,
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
        let places = hud.read(cx).places.clone();
        let subscriptions = vec![
            search_changes,
            cx.observe(&hud, |gui, _, cx| gui.hud_changed(cx)),
            cx.observe(&places, |gui, _, cx| gui.hud_changed(cx)),
        ];
        let hud_editor = HudEditor::new(window, cx);
        Self {
            modules,
            own,
            actions,
            shared,
            hud,
            palette,
            states: Vec::new(),
            editors: HashMap::new(),
            adding: HashMap::new(),
            panels: HashMap::new(),
            moved: Vec::new(),
            unfolded: HashSet::new(),
            folded: HashSet::new(),
            dropdown: None,
            typing: None,
            motion: Motion::default(),
            capturing: None,
            search,
            drag: None,
            hud_editor,
            focus: cx.focus_handle(),
            refreshing: None,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn handle(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Open => self.open(window, cx),
            Command::Close => {
                self.refreshing = None;
                self.drag = None;
                self.dropdown = None;
                self.typing = None;
                self.capture(None);
                self.close_hud_editor(cx);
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
        self.motion.clear();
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
        let (mut kept, mut fields) = (HashMap::new(), HashMap::new());
        // They also show while they fold up.
        let unfolded = self.states.iter().filter(|state| {
            let name = state.module.name();
            self.unfolded.contains(name) || self.motion.shows(&module::fold(name))
        });
        let element = self.element_settings();
        let shown = unfolded
            .map(|state| (state, "", state.settings.as_slice()))
            .chain(
                element
                    .as_ref()
                    .map(|(state, path, nodes)| (*state, path.as_str(), nodes.as_slice())),
            );
        for (state, prefix, nodes) in shown {
            visit(nodes, prefix, &mut |path, node| {
                let key = (state.module.name(), path.to_owned());
                if matches!(node.value, NodeValue::List { .. }) {
                    let field = adding.remove(&key).unwrap_or_else(|| {
                        cx.new(|cx| InputState::new(window, cx).placeholder("Add"))
                    });
                    fields.insert(key, field);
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
        self.adding = fields;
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
        if !self.unfolded.remove(module) {
            self.unfolded.insert(module);
        }
        self.sync_editors(window, cx);
        cx.notify();
    }

    /// For `on_hover` of the element with that name.
    fn hovering(id: String, cx: &Context<Self>) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        cx.listener(move |gui, is_hovered: &bool, _, cx| {
            gui.motion.set_hovered(&id, *is_hovered);
            cx.notify();
        })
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

    /// The search field.
    fn bar(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette;
        let is_used = self.search.focus_handle(cx).is_focused(window)
            || !self.search.read(cx).value().is_empty();
        let used = self.motion.switch("bar", is_used, window);
        h_flex()
            .id("bar")
            .occlude()
            .h(px(44.0))
            .w(px(340.0))
            .px_2()
            .rounded(px(12.0))
            .border_1()
            .border_color(mix(palette.border, palette.accent.opacity(0.7), used))
            .bg(palette.window)
            .child(
                Input::new(&self.search)
                    .small()
                    .appearance(false)
                    .cleanable(true)
                    .prefix(
                        Icon::empty()
                            .path("icons/search.svg")
                            .size(px(14.0))
                            .text_color(mix(palette.faint, palette.accent, used)),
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
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase.capture() {
                            gui.update(cx, |gui, cx| {
                                gui.drag(event, cx);
                                gui.drag_element(event, window, cx);
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let gui = gui.clone();
                    move |event: &MouseDownEvent, phase, _, cx| {
                        if phase.capture() {
                            gui.update(cx, |gui, cx| {
                                gui.leave_dropdown(|menu| menu.contains(event.position), cx);
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let gui = gui.clone();
                    move |event: &ScrollEvent, phase, _, cx| {
                        if phase.capture() {
                            gui.update(cx, |gui, cx| {
                                gui.leave_dropdown(|menu| menu.scrolls(event.position), cx);
                            });
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        gui.update(cx, |gui, cx| {
                            gui.drop(cx);
                            gui.drop_element(cx);
                        });
                    }
                });
            },
        )
    }

    /// Closes the menu that is open, unless it is `used`.
    fn leave_dropdown(&mut self, used: impl Fn(&Dropdown) -> bool, cx: &mut Context<Self>) {
        if self.dropdown.as_ref().is_some_and(|menu| !used(menu)) {
            self.close_dropdown(cx);
        }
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

/// What a floating button looks like, before it has something in it.
fn button(id: &str, palette: Palette, hovered: f32, cx: &Context<ClickGui>) -> Stateful<Div> {
    h_flex()
        .id(SharedString::from(id.to_owned()))
        .on_hover(ClickGui::hovering(id.to_owned(), cx))
        .occlude()
        .h(px(44.0))
        .px_3()
        .gap_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(mix(palette.border, palette.accent.opacity(0.7), hovered))
        .bg(palette.window)
        .text_size(px(13.0))
        .text_color(mix(palette.muted, palette.text, hovered))
        .cursor_pointer()
        .active(|button| button.opacity(0.8))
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
        self.motion.next_frame();
        div()
            .id("click-gui")
            .size_full()
            .relative()
            .overflow_hidden()
            .track_focus(&self.focus)
            .text_color(palette.text)
            .text_size(px(14.0))
            .on_key_down(cx.listener(|gui, event: &KeyDownEvent, window, cx| {
                let is_escape = event.keystroke.key == "escape";
                if is_escape && gui.close_dropdown(cx) || gui.hud_editor_key(event, window, cx) {
                    return;
                }
                if is_escape {
                    gui.close();
                }
            }))
            .child(Self::track_drag(cx))
            .map(|gui| {
                if self.hud_editor.is_open {
                    return gui.child(self.hud_editor(window, cx));
                }
                gui.children(self.panels(window, cx)).child(
                    h_flex()
                        .absolute()
                        .top(px(20.0))
                        .w_full()
                        .justify_center()
                        .child(
                            div()
                                .relative()
                                .child(self.bar(window, cx))
                                .children(self.hud_button(window, cx)),
                        ),
                )
            })
            .into_any_element()
    }
}
