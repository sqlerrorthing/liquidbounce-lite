//! What a [`Component`] is, and how the HUD calls it without knowing which one it is.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;
use std::sync::{Arc, LazyLock};

use client::hud::{HudState, Settings};
use gpui::{AnyElement, IntoElement};
use module::__private::inventory;

use super::HudContext;

/// A part of the HUD; see [the module](super).
pub(crate) trait Component: Settings {
    /// What it shows of the game, `()` for nothing.
    type Data: Debug + PartialEq + Send + Sync + 'static;

    /// Looks at the game, on its thread and once a tick. `None` if there is nothing to show.
    fn read(&self) -> Option<Self::Data>;

    /// What to show in the editor when there is nothing to [`read`](Self::read). It may look
    /// at the game too. Without it, the editor shows a box with the component's name.
    fn preview(&self) -> Option<Self::Data> {
        None
    }

    /// Shows what was read last, on the thread of the GUI.
    fn render(&self, data: &Self::Data, cx: &mut HudContext<'_>) -> impl IntoElement;
}

/// The [`Component::Data`] of any component.
trait AnyData: Any + Debug + Send + Sync {
    fn equals(&self, other: &dyn AnyData) -> bool;
}

impl<T: Debug + PartialEq + Send + Sync + 'static> AnyData for T {
    fn equals(&self, other: &dyn AnyData) -> bool {
        (other as &dyn Any).downcast_ref() == Some(self)
    }
}

/// What an element read.
#[derive(Debug, Clone)]
pub(super) struct Data(Arc<dyn AnyData>);

impl PartialEq for Data {
    fn eq(&self, other: &Self) -> bool {
        (*self.0).equals(&*other.0)
    }
}

/// How to use a component. `#[component]` registers it.
pub(crate) struct Renderer {
    component: TypeId,
    read: fn(&dyn Settings, is_editing: bool) -> Option<Data>,
    render: fn(&dyn Settings, &Data, &mut HudContext<'_>) -> Option<AnyElement>,
}

inventory::collect!(Renderer);

impl Renderer {
    pub(crate) const fn of<T: Component>() -> Self {
        Self {
            component: TypeId::of::<T>(),
            read: |settings, is_editing| {
                let component = settings.get::<T>()?;
                let data = component.read();
                let data = data.or_else(|| is_editing.then(|| component.preview())?);
                Some(Data(Arc::new(data?)))
            },
            render: |settings, data, cx| {
                let data = (&*data.0 as &dyn Any).downcast_ref()?;
                let content = settings.get::<T>()?.render(data, cx);
                Some(content.into_any_element())
            },
        }
    }

    fn find(settings: &dyn Settings) -> Option<&'static Self> {
        static ALL: LazyLock<HashMap<TypeId, &'static Renderer>> = LazyLock::new(|| {
            let all = inventory::iter::<Renderer>.into_iter();
            all.map(|it| (it.component, it)).collect()
        });
        ALL.get(&(settings as &dyn Any).type_id()).copied()
    }
}

/// The HUD, with what its elements read from the game.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HudContent {
    pub(crate) state: HudState,
    /// By the path of the element. Those without anything to show are missing.
    data: BTreeMap<String, Data>,
}

impl HudContent {
    /// Has the elements read the game, on its thread.
    pub(crate) fn read(state: HudState, is_editing: bool) -> Self {
        let elements = state.elements.shown().into_iter();
        let data = elements
            .filter_map(|shown| {
                let settings = &*shown.element.settings;
                let data = (Renderer::find(settings)?.read)(settings, is_editing)?;
                Some((shown.path, data))
            })
            .collect();
        Self { state, data }
    }

    /// With another state of the client. The game is only read again if the elements changed.
    pub(crate) fn with_state(&self, state: HudState, is_editing: bool) -> Self {
        if state.elements != self.state.elements {
            return Self::read(state, is_editing);
        }
        Self {
            state,
            data: self.data.clone(),
        }
    }

    /// `None` if the element at this path has nothing to show.
    pub(super) fn data(&self, path: &str) -> Option<&Data> {
        self.data.get(path)
    }
}

/// Shows a component with what it read.
pub(super) fn render(
    settings: &dyn Settings,
    data: &Data,
    cx: &mut HudContext<'_>,
) -> Option<AnyElement> {
    (Renderer::find(settings)?.render)(settings, data, cx)
}
