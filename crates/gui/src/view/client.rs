//! The tabs next to the search field, and the one with the settings of the client itself:
//! every module of [`Category::Client`] is a section there, instead of a row in a panel.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_component::switch::Switch;
use gpui_component::{Icon, Sizable, h_flex, v_flex};
use module::Category;

use super::ClickGui;
use super::hint::hint;
use super::panel::{GAP, TOP};
use super::theme::{category_icon, mix};
use crate::model::{ModuleState, title};

const WIDTH: f32 = 620.0;
/// With less room than this the sections are below each other.
const TWO_COLUMNS: f32 = 520.0;
/// With less room than this the tabs next to the search field are only icons.
const TAB_NAMES: f32 = 780.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Tab {
    /// A panel for each category.
    #[default]
    Modules,
    Client,
}

impl Tab {
    const ALL: [Self; 2] = [Self::Modules, Self::Client];

    /// Where a module is.
    pub(super) fn of(category: Category) -> Self {
        match category {
            Category::Client => Self::Client,
            _ => Self::Modules,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Modules => "Modules",
            Self::Client => "Client",
        }
    }

    const fn icon(self) -> &'static str {
        match self {
            Self::Modules => "icons/layout-grid.svg",
            Self::Client => category_icon(Category::Client),
        }
    }

    /// The name of its moving value: how much of it shows.
    pub(super) fn motion(self) -> String {
        format!("tab-{}", self.name())
    }
}

impl ClickGui {
    /// Whether there is no room for the tabs with their names.
    pub(super) fn is_narrow(window: &Window) -> bool {
        window.viewport_size().width < px(TAB_NAMES)
    }

    /// To the left of the search field, which stays in the middle.
    pub(super) fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = self.palette;
        let is_narrow = Self::is_narrow(window);
        let tabs = Tab::ALL.map(|tab| {
            let on = self.motion.switch(&tab.motion(), self.tab == tab, window);
            let id = format!("choose-{}", tab.name());
            let hovered = self.motion.hover(&id, window);
            let hover = palette.control_hover;
            let color = mix(
                mix(palette.muted, palette.text, hovered),
                palette.on_accent(),
                on,
            );
            h_flex()
                .id(SharedString::from(id.clone()))
                .on_hover(Self::hovering(id, cx))
                .h_full()
                .px_2p5()
                .gap_1p5()
                .rounded(px(8.0))
                .cursor_pointer()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .bg(mix(
                    mix(hover.opacity(0.0), hover, hovered),
                    palette.accent,
                    on,
                ))
                .text_color(color)
                .active(|tab| tab.opacity(0.8))
                .on_click(cx.listener(move |gui, _, window, cx| gui.show_tab(tab, window, cx)))
                .child(Icon::empty().path(tab.icon()).size(px(15.0)))
                .when(!is_narrow, |button| button.child(tab.name()))
        });
        h_flex()
            .id("tabs")
            .occlude()
            .absolute()
            .top_0()
            .right(relative(1.0))
            .mr_2()
            .h(px(44.0))
            .p(px(5.0))
            .gap_1()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.window)
            .children(tabs)
    }

    fn show_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.close_dropdown(cx);
        self.typing = None;
        let placeholder = match tab {
            Tab::Modules => super::SEARCH_MODULES,
            Tab::Client => "Search settings",
        };
        self.search.update(cx, |search, cx| {
            search.set_placeholder(placeholder, window, cx);
        });
        self.sync_editors(window, cx);
        cx.notify();
    }

    /// What is below the search field. One tab fades into the other.
    pub(super) fn tab(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut tabs = Tab::ALL;
        // The chosen one gets the mouse.
        tabs.sort_by_key(|tab| *tab == self.tab);
        tabs.into_iter()
            .filter_map(|tab| {
                let shown = self.motion.switch(&tab.motion(), self.tab == tab, window);
                let content = (shown > 0.0).then(|| match tab {
                    Tab::Modules => self.panels(window, cx),
                    Tab::Client => self.client(window, cx).into_iter().collect(),
                })?;
                let layer = div()
                    .absolute()
                    .top(px(10.0) * (1.0 - shown))
                    .left_0()
                    .size_full()
                    .opacity(shown)
                    .children(content);
                Some(layer.into_any_element())
            })
            .collect()
    }

    /// The settings of the client, all of them unfolded.
    fn client(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let screen = window.viewport_size();
        let width = px(WIDTH).min(screen.width - px(2.0 * GAP));
        let count = if width < px(TWO_COLUMNS) { 1 } else { 2 };

        let search = self.search.read(cx).value().trim().to_lowercase();
        let mut columns = vec![Vec::new(); count];
        let mut opacity = 0.0_f32;
        let states = self.states.iter();
        let states = states.filter(|state| Tab::of(state.module.info().category) == Tab::Client);
        for (index, state) in states.enumerate() {
            let is_found = search.is_empty() || state.matches(&search);
            let id = format!("found-{}", state.module.name());
            let found = self.motion.fold(&id, is_found, window);
            opacity = opacity.max(found);
            if found > 0.0 {
                columns[index % count].push((state, id, found));
            }
        }
        if opacity <= 0.0 {
            return None;
        }
        let columns: Vec<_> = columns
            .into_iter()
            .map(|sections| {
                let sections: Vec<_> = sections
                    .into_iter()
                    .map(|(state, id, found)| {
                        // The gap below goes away with it.
                        let section = div().pb(px(GAP)).child(self.section(state, window, cx));
                        self.motion.wrap(&id, found, section)
                    })
                    .collect();
                v_flex().flex_1().min_w_0().children(sections)
            })
            .collect();
        let page = h_flex()
            .id("client")
            .absolute()
            .left(((screen.width - width) / 2.0).round())
            .top(px(TOP))
            .w(width)
            .max_h((screen.height - px(TOP)).max(px(120.0)))
            .overflow_y_scroll()
            .opacity(opacity.min(1.0))
            .items_start()
            .gap(px(GAP))
            .children(columns);
        Some(page.into_any_element())
    }

    /// A module of the client: its name, and its settings below.
    fn section(
        &self,
        state: &ModuleState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = self.palette;
        let (module, info) = (state.module.clone(), state.module.info());
        let name = module.name();
        let can_toggle = !info.not_activatable;
        let header = h_flex()
            .id(SharedString::from(format!("section-{name}")))
            .w_full()
            .h(px(32.0))
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().flex_1().min_w_0().truncate().child(title(name)))
            .when(can_toggle, |header| {
                header.child(
                    Switch::new(SharedString::from(format!("enable-{name}")))
                        .small()
                        .checked(state.enabled)
                        .on_change(cx.listener(move |gui, _, _, _| gui.toggle(&module))),
                )
            });
        let header = match info.description {
            Some(description) => hint(header, description, palette).into_any_element(),
            None => header.into_any_element(),
        };
        v_flex()
            .id(SharedString::from(format!("client-{name}")))
            .w_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|gui, _, window, cx| gui.leave_field(window, cx)),
            )
            .px_3()
            .py_1p5()
            .rounded(px(12.0))
            .border_1()
            .border_color(palette.border)
            .bg(palette.window)
            .child(header)
            .when(can_toggle, |section| {
                section.child(self.bind(state, window, cx))
            })
            .children(self.settings(&state.module, "", &state.settings, window, cx))
    }
}
