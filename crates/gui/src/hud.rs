//! The HUD: its components, each at its place.
//!
//! A component is a struct with settings, like a module. It [reads](Component::read) what it
//! needs of the game and [shows](Component::render) that. `#[component]` is all it takes to
//! have it in the HUD and its editor, where it can be added, dragged and set up:
//!
//! ```ignore
//! /// How well you are.
//! #[component(at(Left = 15, Top = 60), enabled)]
//! pub struct Health {
//!     #[config(range = 8..=48, default = 16, suffix = "px")]
//!     size: u32,
//!     #[config(flatten)]
//!     tint: Tint,
//! }
//!
//! impl Component for Health {
//!     type Data = f32;
//!
//!     fn read(&self) -> Option<f32> {
//!         let health = LocalPlayer::get()?.health();
//!         (health < 20.0).then_some(health)
//!     }
//!
//!     fn preview(&self) -> Option<f32> {
//!         Some(14.0)
//!     }
//!
//!     fn render(&self, health: &f32, cx: &mut HudContext<'_>) -> impl IntoElement {
//!         let text = div().text_size(px(self.size as f32));
//!         text.text_color(self.tint.color(cx.palette)).child(short(*health))
//!     }
//! }
//! ```
//!
//! * `read` runs on the game's thread, once a tick, while the element is in the HUD and the
//!   player in a world. It asks the game with [`client::world`], and `None` hides the element.
//! * `preview` stands in for it in the editor, so that there is something to arrange. It is
//!   not needed: the editor shows a box with the name then.
//! * `render` runs on the thread of the GUI, for every frame while something moves. It cannot
//!   ask the game, and only runs again once the data or the settings are others.
//!
//! An element pops in when it comes, with its `preview` too, and out when there is nothing to
//! show any more, with what it read last. A `read` after a `preview` changes it in place.
//!
//! What the client itself has, like the modules, is in the [`HudContext`].
//!
//! The parts of `#[component]`:
//! * `at(Left = 15, Top = 15)`: the anchors and the distance to them until it is moved
//! * `enabled`: shows from the beginning
//! * `many`: the user can add any number of it
//! * `name = "..."`: instead of the struct's name
//!
//! The description comes from the `///` comment, and `Config`, `Debug`, `Clone` and
//! `PartialEq` are derived.
//!
//! Items and faces are drawn by the game: `cx.picture(..)` leaves room for them, and the view
//! tells where with [`Pictures`].

mod component;
pub mod components;
mod tint;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use client::hud::{
    Element, HorizontalAnchor, HudModule, HudState, Notification, Picture, Placement, RichText,
    Shown, TabGuiState, VerticalAnchor,
};
use configuration::Color;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, FontWeight, HighlightStyle, Hsla,
    IntoElement, ParentElement, Pixels, Render, SharedString, StrikethroughStyle, Styled,
    StyledText, TextRun, UnderlineStyle, Window, canvas, div, font, hsla, px, relative, rgba,
};
use gpui_component::{Icon, h_flex};

use crate::motion::Motion;
use crate::platform::{FONT, Pictures};
use crate::pop::{Pop, Pose};
use crate::scene::{Posed, mark};
use crate::theme::Palette;
use crate::{Look, PlacedPicture};

use component::Data;
pub(crate) use component::{Component, HudContent, Renderer};
pub(crate) use macros::component;
pub(crate) use tint::Tint;

/// Behind what is written over the game.
const BACKGROUND: Hsla = Hsla {
    h: 0.64,
    s: 0.16,
    l: 0.075,
    a: 0.72,
};
const RADIUS: f32 = 8.0;
const TEXT_SIZE: f32 = 14.0;

/// What the HUD shows, for its view and the editor.
pub(crate) struct HudModel {
    /// As the game has it. `None` while the HUD is off.
    content: Option<HudContent>,
    pub(crate) palette: Palette,
    /// Whether elements show that are empty.
    is_editing: bool,
    /// An element that is held in the editor. The game does not know yet where.
    moved: Option<(String, Placement)>,
    /// Whether the mouse still holds it.
    is_held: bool,
    pub(crate) places: Entity<Places>,
}

/// Where the elements are, in the logical pixels of the HUD.
#[derive(Default)]
pub(crate) struct Places {
    pub(crate) elements: BTreeMap<String, Bounds<Pixels>>,
    /// How large these pixels are.
    pub(crate) scale: f32,
}

impl HudModel {
    pub(crate) fn new(look: Look, cx: &mut Context<Self>) -> Self {
        Self {
            content: None,
            palette: Palette::new(look.accent),
            is_editing: false,
            moved: None,
            is_held: false,
            places: cx.new(|_| Places::default()),
        }
    }

    pub(crate) fn state(&self) -> Option<&HudState> {
        self.content.as_ref().map(|content| &content.state)
    }

    pub(crate) fn set_content(&mut self, content: Option<HudContent>, cx: &mut Context<Self>) {
        self.content = content;
        if !self.is_held {
            self.settle();
        }
        cx.notify();
    }

    pub(crate) fn set_editing(&mut self, is_editing: bool, cx: &mut Context<Self>) {
        self.is_editing = is_editing;
        self.moved = None;
        self.is_held = false;
        cx.notify();
    }

    /// Shows an element where the mouse holds it.
    pub(crate) fn hold(&mut self, path: String, placement: Placement, cx: &mut Context<Self>) {
        self.is_held = true;
        self.moved = Some((path, placement));
        cx.notify();
    }

    /// Shows a dropped element there until the game has it there too.
    pub(crate) fn drop_at(&mut self, path: String, placement: Placement, cx: &mut Context<Self>) {
        self.hold(path, placement, cx);
        self.is_held = false;
        self.settle();
    }

    /// Forgets where the element was dropped, if the game knows.
    fn settle(&mut self) {
        self.moved.take_if(|(path, placement)| {
            let place = self.content.as_mut();
            let place = place.and_then(|content| content.state.elements.element_mut(path));
            place.is_none_or(|element| element.placement == *placement)
        });
    }

    /// The game's place counts again: it is about to change.
    pub(crate) fn release(&mut self, cx: &mut Context<Self>) {
        self.is_held = false;
        if self.moved.take().is_some() {
            cx.notify();
        }
    }

    /// What to show now.
    fn shown_content(&self) -> Option<HudContent> {
        let mut content = self.content.clone()?;
        if let Some((path, placement)) = &self.moved
            && let Some(element) = content.state.elements.element_mut(path)
        {
            element.placement = *placement;
        }
        Some(content)
    }
}

pub(crate) struct HudView {
    model: Entity<HudModel>,
    pictures: Pictures,
    motion: Motion,
    /// Those that show, and whether they are still in the list.
    notifications: Vec<(Notification, bool)>,
    widgets: Widgets,
    /// The last one, also when the HUD is off.
    state: HudState,
}

/// The elements on the screen, from the lowest to the topmost, each with how it shows now.
#[derive(Default)]
struct Widgets(Vec<(Widget, Pose)>);

/// An element as it showed last.
#[derive(Clone)]
struct Widget {
    path: String,
    element: Element,
    /// `None` for a [placeholder](HudContext::placeholder).
    data: Option<Data>,
    pop: Pop,
}

impl Widgets {
    /// What is new pops in, and what has nothing to show any more pops out the way it was.
    fn sync(&mut self, content: Option<&HudContent>, is_editing: bool) {
        let now = Instant::now();
        let mut last = std::mem::take(&mut self.0);
        let shown = content.map_or_else(Vec::new, |content| content.state.elements.shown());
        let current = shown.into_iter().filter_map(|Shown { path, element }| {
            let data = content?.data(&path).cloned();
            if data.is_none() && !is_editing {
                return None;
            }
            let was = last.iter().position(|(it, _)| it.element.id == element.id);
            let mut pop = was.map_or_else(Pop::default, |index| last.remove(index).0.pop);
            pop.set_open(true, now);
            Some(Widget {
                path,
                element: element.clone(),
                data,
                pop,
            })
        });
        let mut widgets: Vec<_> = current.collect();
        widgets.extend(last.into_iter().map(|(mut widget, _)| {
            widget.pop.set_open(false, now);
            widget
        }));
        widgets.sort_by_key(|widget| widget.element.placement.layer);
        let posed = widgets.into_iter();
        self.0 = posed
            .filter_map(|widget| Some((widget.pop.pose(now)?, widget)))
            .map(|(pose, widget)| (widget, pose))
            .collect();
    }
}

/// What a component needs to draw itself.
pub(crate) struct HudContext<'a> {
    pub(crate) modules: &'a [HudModule],
    pub(crate) tab_gui: &'a TabGuiState,
    /// Where the element is.
    pub(crate) placement: Placement,
    notifications: &'a [(Notification, bool)],
    pub(crate) palette: Palette,
    pictures: &'a Pictures,
    pub(crate) motion: &'a Motion,
    pub(crate) window: &'a mut Window,
    pub(crate) app: &'a mut App,
    /// The editor is open. What is empty should show something to grab.
    pub(crate) is_editing: bool,
}

impl HudView {
    pub(crate) fn new(model: Entity<HudModel>, pictures: Pictures, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            pictures,
            motion: Motion::default(),
            notifications: Vec::new(),
            widgets: Widgets::default(),
            state: HudState::default(),
        }
    }

    /// Keeps the notifications that are over until they are out of sight.
    fn sync_notifications(&mut self) {
        let state = &self.state;
        let mut gone = std::mem::take(&mut self.notifications);
        gone.retain(|(old, _)| {
            state.notifications.iter().all(|new| new.id != old.id)
                && self
                    .motion
                    .shows(&components::notifications::notification(old))
        });
        let current = state.notifications.iter().cloned();
        self.notifications = current
            .map(|notification| (notification, true))
            .chain(gone.into_iter().map(|(old, _)| (old, false)))
            .collect();
    }
}

impl Render for HudView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.pictures.clear();
        let model = self.model.read(cx);
        let (palette, is_editing, places) = (model.palette, model.is_editing, model.places.clone());
        let content = model.shown_content();
        places.update(cx, |places, cx| {
            let scale = window.scale_factor();
            let shown = content.as_ref().map(|it| it.state.elements.shown());
            let is_shown = |path: &String| {
                let mut shown = shown.iter().flatten();
                shown.any(|element| element.path == *path)
            };
            let count = places.elements.len();
            places.elements.retain(|path, _| is_shown(path));
            #[allow(clippy::float_cmp)]
            if places.scale != scale || places.elements.len() != count {
                places.scale = scale;
                cx.notify();
            }
        });
        self.widgets.sync(content.as_ref(), is_editing);
        if let Some(content) = content {
            self.state = content.state;
        }
        if self.widgets.0.is_empty() {
            self.motion.clear();
            self.notifications.clear();
            return div().into_any_element();
        }
        self.motion.next_frame();
        self.sync_notifications();
        let mut context = HudContext {
            modules: &self.state.modules,
            tab_gui: &self.state.tab_gui,
            placement: Placement::default(),
            notifications: &self.notifications,
            palette,
            pictures: &self.pictures,
            motion: &self.motion,
            window,
            app: cx,
            is_editing,
        };
        let widgets = self.widgets.0.iter();
        let elements: Vec<_> = widgets
            .filter_map(|(widget, pose)| {
                let Element {
                    info,
                    placement,
                    settings,
                    ..
                } = &widget.element;
                context.placement = *placement;
                let content = match &widget.data {
                    Some(data) => component::render(&**settings, data, &mut context)?,
                    None => context.placeholder(info.name),
                };
                if *pose != Pose::SHOWN || !widget.pop.is_open() {
                    context.window.request_animation_frame();
                }
                Some(placed(content, widget, *pose, &self.pictures, &places))
            })
            .collect();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .font_family(FONT)
            .text_color(palette.text)
            .text_size(px(TEXT_SIZE))
            .line_height(relative(1.25))
            .children(elements)
            .into_any_element()
    }
}

/// Puts an element where it belongs, whatever its size is, and remembers where that is.
#[allow(clippy::cast_precision_loss)]
fn placed(
    content: AnyElement,
    widget: &Widget,
    pose: Pose,
    pictures: &Pictures,
    places: &Entity<Places>,
) -> AnyElement {
    let Placement {
        horizontal,
        horizontal_offset,
        vertical,
        vertical_offset,
        ..
    } = widget.element.placement;
    let (x, y) = (px(horizontal_offset as f32), px(vertical_offset as f32));
    // What goes away cannot be edited any more.
    let places = widget.pop.is_open().then(|| places.clone());
    let path = widget.path.clone();
    let place = Rc::new(Cell::new(Bounds::default()));
    let measured = place.clone();
    let room = div()
        .absolute()
        .size_full()
        .flex()
        .on_children_prepainted(move |bounds, _, cx| {
            let Some(bounds) = bounds.first() else {
                return;
            };
            measured.set(*bounds);
            let Some(places) = &places else {
                return;
            };
            places.update(cx, |places, cx| {
                if places.elements.get(&path) != Some(bounds) {
                    places.elements.insert(path.clone(), *bounds);
                    cx.notify();
                }
            });
        });
    let room = match horizontal {
        HorizontalAnchor::Left => room.left_0().justify_start(),
        HorizontalAnchor::Center => room.left(relative(0.5)).justify_start(),
        HorizontalAnchor::CenterTranslated => room.left_0().justify_center(),
        HorizontalAnchor::Right => room.left_0().justify_end(),
    };
    let room = match vertical {
        VerticalAnchor::Top => room.top_0().items_start(),
        VerticalAnchor::Center => room.top(relative(0.5)).items_start(),
        VerticalAnchor::CenterTranslated => room.top_0().items_center(),
        VerticalAnchor::Bottom => room.top_0().items_end(),
    };
    let from_right = horizontal == HorizontalAnchor::Right;
    let from_bottom = vertical == VerticalAnchor::Bottom;
    let room = room.child(
        div()
            .flex_none()
            .relative()
            .left(if from_right { -x } else { x })
            .top(if from_bottom { -y } else { y })
            .child(content),
    );
    if pose == Pose::SHOWN {
        return room.into_any_element();
    }
    posed(room, pose, place, pictures).into_any_element()
}

/// Paints over all of the parent.
fn layer(paint: impl FnOnce(Bounds<Pixels>, &mut Window) + 'static) -> impl IntoElement {
    let layer = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(bounds, window),
    );
    layer.absolute().left_0().top_0().size_full()
}

/// Shows `content` with a pose around the middle of `place`, which is known once it is laid
/// out.
fn posed(content: Div, pose: Pose, place: Rc<Cell<Bounds<Pixels>>>, pictures: &Pictures) -> Div {
    let (started, ended) = (pictures.clone(), pictures.clone());
    let start = layer(move |bounds, window| {
        let scale = window.scale_factor();
        let center = place.get().center().map(|at| at.as_f32() * scale);
        let index = started.start_pose(Posed { pose, center });
        window.paint_quad(mark(bounds, Some(index)));
    });
    let end = layer(move |bounds, window| {
        ended.end_pose();
        window.paint_quad(mark(bounds, None));
    });
    let room = div().absolute().left_0().top_0().size_full();
    room.child(start).child(content).child(end)
}

impl HudContext<'_> {
    /// What the editor shows of an element that shows nothing, so that it can be grabbed.
    fn placeholder(&self, text: impl Into<SharedString>) -> AnyElement {
        card()
            .px_3()
            .py_2()
            .whitespace_nowrap()
            .text_color(self.palette.muted)
            .child(text.into())
            .into_any_element()
    }

    /// Room for something the game draws, with this width and height.
    fn picture(&self, picture: Picture, size: f32) -> Div {
        let pictures = self.pictures.clone();
        let paint = canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let scale = window.scale_factor();
                pictures.push(PlacedPicture {
                    picture,
                    position: [bounds.origin.x, bounds.origin.y].map(|at| at.as_f32() * scale),
                    size: bounds.size.width.as_f32() * scale,
                });
            },
        );
        div().size(px(size)).flex_none().child(paint.size_full())
    }

    /// The width of a line of text.
    fn width(&self, text: &str, size: f32, weight: FontWeight) -> Pixels {
        let mut font = font(FONT);
        font.weight = weight;
        let run = TextRun {
            len: text.len(),
            font,
            color: self.palette.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = text.replace('\n', " ").into();
        let line = self
            .window
            .text_system()
            .shape_line(text, px(size), &[run], None);
        line.width()
    }

    /// The title of a card.
    fn heading(&self, icon: &'static str, title: &'static str) -> impl IntoElement + use<> {
        let palette = self.palette;
        h_flex()
            .px_3()
            .py_1p5()
            .gap_2()
            .border_b_1()
            .border_color(palette.border)
            .text_size(px(13.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                Icon::empty()
                    .path(icon)
                    .size(px(14.0))
                    .text_color(palette.accent),
            )
            .child(title)
    }
}

/// The box around most elements.
fn card() -> Div {
    div()
        .rounded(px(RADIUS))
        .bg(BACKGROUND)
        .border_1()
        .border_color(hsla(0.0, 0.0, 1.0, 0.06))
}

/// A line of the game's text.
fn rich(text: &RichText) -> AnyElement {
    let mut line = String::new();
    let mut styles = Vec::new();
    for span in &text.0 {
        let start = line.len();
        line.push_str(&span.text.replace(['\n', '\r'], " "));
        let style = HighlightStyle {
            color: span.color.map(color),
            font_weight: span.bold.then_some(FontWeight::BOLD),
            underline: span.underlined.then(|| UnderlineStyle {
                thickness: px(1.0),
                ..UnderlineStyle::default()
            }),
            strikethrough: span.strikethrough.then(|| StrikethroughStyle {
                thickness: px(1.0),
                ..StrikethroughStyle::default()
            }),
            ..HighlightStyle::default()
        };
        styles.push((start..line.len(), style));
    }
    h_flex()
        .whitespace_nowrap()
        .when(!line.is_empty(), |text| {
            text.child(StyledText::new(line).with_highlights(styles))
        })
        .into_any_element()
}

fn color(color: Color) -> Hsla {
    rgba(color.to_rgba_u32()).into()
}
