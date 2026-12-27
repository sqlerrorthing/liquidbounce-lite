//! The HUD: its components, each at its place.
//!
//! A component is a struct with settings, like a module, and a [`render`](Component::render)
//! that shows it. `#[component]` is all it takes to have it in the HUD and its editor, where
//! it can be added, dragged and set up:
//!
//! ```ignore
//! /// How often the screen is drawn.
//! #[component(at(Left = 15, Top = 60), enabled)]
//! pub struct Fps {
//!     #[config(range = 8..=48, default = 16, suffix = "px")]
//!     size: u32,
//!     #[config(flatten)]
//!     tint: Tint,
//! }
//!
//! impl Component for Fps {
//!     fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement> {
//!         let player = cx.state.data.player.as_ref()?;
//!         let text = div().text_size(px(self.size as f32));
//!         Some(text.text_color(self.tint.color(cx.palette)).child(player.fill("{fps} FPS")))
//!     }
//! }
//! ```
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
//! The game sends a [`HudState`] whenever something changed. Items and faces are drawn by the
//! game: the view leaves room for them and tells where, with [`Pictures`].

pub mod components;
mod sample;
mod tint;

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use client::hud::{
    HorizontalAnchor, HudState, Notification, Picture, Placement, RichText, Settings, Shown,
    VerticalAnchor,
};
use configuration::Color;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, FontWeight, HighlightStyle, Hsla,
    IntoElement, ParentElement, Pixels, Render, StrikethroughStyle, Styled, StyledText, TextRun,
    UnderlineStyle, Window, canvas, div, font, hsla, px, relative, rgba,
};
use gpui_component::{Icon, h_flex};
use module::__private::inventory;

use crate::motion::Motion;
use crate::platform::{FONT, Pictures};
use crate::theme::Palette;
use crate::{Look, PlacedPicture};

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
    state: Option<HudState>,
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
            state: None,
            palette: Palette::new(look.accent),
            is_editing: false,
            moved: None,
            is_held: false,
            places: cx.new(|_| Places::default()),
        }
    }

    pub(crate) fn state(&self) -> Option<&HudState> {
        self.state.as_ref()
    }

    pub(crate) fn set_state(&mut self, state: Option<Box<HudState>>, cx: &mut Context<Self>) {
        self.state = state.map(|state| *state);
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
            let place = self.state.as_mut();
            let place = place.and_then(|state| state.elements.element_mut(path));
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
    fn shown_state(&self) -> Option<HudState> {
        let mut state = self.state.clone()?;
        if let Some((path, placement)) = &self.moved
            && let Some(element) = state.elements.element_mut(path)
        {
            element.placement = *placement;
        }
        if self.is_editing {
            sample::fill(&mut state);
        }
        // There is nothing to say about nobody.
        state.data.player.is_some().then_some(state)
    }
}

pub(crate) struct HudView {
    model: Entity<HudModel>,
    pictures: Pictures,
    motion: Motion,
    /// Those that show, and whether they are still in the list.
    notifications: Vec<(Notification, bool)>,
}

/// What a component needs to draw itself.
pub(crate) struct HudContext<'a> {
    pub(crate) state: &'a HudState,
    notifications: &'a [(Notification, bool)],
    pub(crate) palette: Palette,
    pictures: &'a Pictures,
    pub(crate) motion: &'a Motion,
    pub(crate) window: &'a mut Window,
    pub(crate) app: &'a mut App,
    /// The editor is open. What is empty should show something to grab.
    pub(crate) is_editing: bool,
}

/// A part of the HUD; see [the module](self).
pub(crate) trait Component: Settings {
    /// `None` if there is nothing to show.
    fn render(&self, cx: &mut HudContext<'_>) -> Option<impl IntoElement>;
}

type Draw = fn(&dyn Settings, &mut HudContext<'_>) -> Option<AnyElement>;

/// How a component is drawn. `#[component]` registers it.
pub(crate) struct Renderer {
    component: TypeId,
    draw: Draw,
}

inventory::collect!(Renderer);

impl Renderer {
    pub(crate) const fn of<T: Component>() -> Self {
        Self {
            component: TypeId::of::<T>(),
            draw: |settings, cx| {
                let content = settings.get::<T>()?.render(cx)?;
                Some(content.into_any_element())
            },
        }
    }
}

static RENDERERS: LazyLock<HashMap<TypeId, Draw>> = LazyLock::new(|| {
    let renderers = inventory::iter::<Renderer>.into_iter();
    renderers.map(|it| (it.component, it.draw)).collect()
});

impl HudView {
    pub(crate) fn new(model: Entity<HudModel>, pictures: Pictures, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            pictures,
            motion: Motion::default(),
            notifications: Vec::new(),
        }
    }

    /// Keeps the notifications that are over until they are out of sight.
    fn sync_notifications(&mut self, state: &HudState) {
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
        let state = model.shown_state();
        places.update(cx, |places, cx| {
            let scale = window.scale_factor();
            let shown = state.as_ref().map(|state| state.elements.shown());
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
        let Some(state) = state else {
            self.motion.clear();
            self.notifications.clear();
            return div().into_any_element();
        };
        self.motion.next_frame();
        self.sync_notifications(&state);
        let mut context = HudContext {
            state: &state,
            notifications: &self.notifications,
            palette,
            pictures: &self.pictures,
            motion: &self.motion,
            window,
            app: cx,
            is_editing,
        };
        let shown = state.elements.shown().into_iter();
        let elements: Vec<_> = shown
            .filter_map(|shown| {
                let settings = &*shown.element.settings;
                let draw = RENDERERS.get(&(settings as &dyn Any).type_id())?;
                Some(placed(
                    draw(settings, &mut context)?,
                    &shown,
                    places.clone(),
                ))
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
fn placed(content: AnyElement, shown: &Shown<'_>, places: Entity<Places>) -> AnyElement {
    let Placement {
        horizontal,
        horizontal_offset,
        vertical,
        vertical_offset,
        ..
    } = shown.element.placement;
    let (x, y) = (px(horizontal_offset as f32), px(vertical_offset as f32));
    let path = shown.path.clone();
    let room = div()
        .absolute()
        .size_full()
        .flex()
        .on_children_prepainted(move |bounds, _, cx| {
            let Some(bounds) = bounds.first() else {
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
    room.child(
        div()
            .flex_none()
            .relative()
            .left(if from_right { -x } else { x })
            .top(if from_bottom { -y } else { y })
            .child(content),
    )
    .into_any_element()
}

impl HudContext<'_> {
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
