//! What GPUI runs on: the game instead of an operating system.
//!
//! There is one window, as large as the game's. The game's thread sends [`Message`]s
//! with input and a tick for each of its frames; a thread of its own runs GPUI and leaves
//! the finished picture in [`Shared`].

mod dispatcher;
mod text;
mod window;

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use anyhow::{Result, anyhow, bail};
use futures::channel::oneshot;
use gpui::{
    Action, ActivityGuard, AnyWindowHandle, BackgroundExecutor, ClipboardItem, CursorStyle,
    DummyKeyboardMapper, ForegroundExecutor, Keymap, Menu, MenuItem, OperatingSystem,
    PathPromptOptions, Platform, PlatformDisplay, PlatformInfo, PlatformInput,
    PlatformKeyboardLayout, PlatformKeyboardMapper, PlatformTarget, PlatformTextSystem,
    PlatformWindow, RunnableVariant, Task, ThermalState, WindowAppearance, WindowParams,
};
use parking_lot::Mutex;

use crate::raster::{Pixel, Rect};
use dispatcher::Dispatcher;
use text::TextSystem;
use window::{Window, WindowState};

/// The font the GUI brings along, so that it does not depend on the system's.
pub(crate) const FONT: &str = "Inter";

/// What the GUI thread waits for.
pub(crate) enum Message {
    Task(RunnableVariant),
    Input(PlatformInput),
    /// Typed text, after the layout and dead keys.
    Text(String),
    Resize(Surface),
    /// The game is about to draw a frame.
    Frame,
    Quit,
}

/// The size of the game's window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Surface {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Pixels in one logical pixel of the GUI.
    pub(crate) scale: f32,
}

/// The newest picture.
#[derive(Default)]
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<Pixel>,
    /// What changed since the game took it last.
    pub(crate) changed: Vec<Rect>,
}

impl Picture {
    fn add_changed(&mut self, areas: Vec<Rect>) {
        /// Each is an upload of its own for the game.
        const MAX: usize = 16;
        for area in areas {
            if !self.changed.iter().any(|old| old.contains(&area)) {
                self.changed.retain(|old| !area.contains(old));
                self.changed.push(area);
            }
        }
        if self.changed.len() > MAX {
            self.changed = self
                .changed
                .drain(..)
                .reduce(Rect::union)
                .into_iter()
                .collect();
        }
    }
}

/// What both threads use.
#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) picture: Mutex<Picture>,
    /// Whether a [`Message::Frame`] waits to be handled; a second one would be pointless.
    pub(crate) frame_requested: AtomicBool,
    /// Whether a text field is focused.
    pub(crate) wants_text: AtomicBool,
    /// Whether the next key becomes the bind of a module.
    pub(crate) capturing: AtomicBool,
    pub(crate) cursor: Mutex<CursorStyle>,
    pub(crate) clipboard: Mutex<Clipboard>,
}

/// The game's clipboard belongs to its thread, so this is a copy.
#[derive(Default)]
pub(crate) struct Clipboard {
    pub(crate) text: Option<String>,
    /// Whether the GUI wrote it and the game has yet to take it.
    pub(crate) written: bool,
}

pub(crate) struct GamePlatform {
    background: BackgroundExecutor,
    foreground: ForegroundExecutor,
    text_system: Arc<TextSystem>,
    messages: Receiver<Message>,
    sender: Sender<Message>,
    shared: Arc<Shared>,
    surface: Cell<Surface>,
    window: RefCell<Option<Rc<WindowState>>>,
    handle: Cell<Option<AnyWindowHandle>>,
}

impl GamePlatform {
    /// The calling thread becomes the GUI thread.
    pub(crate) fn new(
        sender: Sender<Message>,
        messages: Receiver<Message>,
        shared: Arc<Shared>,
        surface: Surface,
    ) -> Result<Self> {
        let dispatcher = Arc::new(Dispatcher::new(sender.clone())?);
        let text_system = TextSystem::new()?;
        Ok(Self {
            background: BackgroundExecutor::new(dispatcher.clone()),
            foreground: ForegroundExecutor::new(dispatcher),
            text_system: Arc::new(text_system),
            messages,
            sender,
            shared,
            surface: Cell::new(surface),
            window: RefCell::default(),
            handle: Cell::default(),
        })
    }

    fn window(&self) -> Option<Rc<WindowState>> {
        self.window.borrow().clone()
    }

    fn handle(&self, message: Message) {
        match message {
            Message::Task(task) => _ = task.run(),
            Message::Input(input) => {
                if let Some(window) = self.window() {
                    window.input(input);
                }
            }
            Message::Text(text) => {
                if let Some(window) = self.window() {
                    window.text(&text);
                }
            }
            Message::Resize(surface) => {
                self.surface.set(surface);
                if let Some(window) = self.window() {
                    window.resize(surface);
                }
            }
            Message::Frame => {
                // Before drawing: what comes after this has to be drawn again.
                self.shared.frame_requested.store(false, Ordering::Release);
                if let Some(window) = self.window() {
                    window.frame();
                }
            }
            Message::Quit => {}
        }
    }
}

#[derive(Debug)]
struct KeyboardLayout;

impl PlatformKeyboardLayout for KeyboardLayout {
    fn id(&self) -> &str {
        "game"
    }

    fn name(&self) -> &str {
        "Game"
    }
}

const UNSUPPORTED: &str = "not available in the game";

impl Platform for GamePlatform {
    fn platform_info(&self) -> PlatformInfo {
        PlatformInfo {
            os: if cfg!(windows) {
                OperatingSystem::Windows
            } else if cfg!(target_os = "macos") {
                OperatingSystem::Mac
            } else {
                OperatingSystem::Linux
            },
            target: PlatformTarget::Native,
        }
    }

    fn background_executor(&self) -> BackgroundExecutor {
        self.background.clone()
    }

    fn foreground_executor(&self) -> ForegroundExecutor {
        self.foreground.clone()
    }

    fn text_system(&self) -> Arc<dyn PlatformTextSystem> {
        self.text_system.clone()
    }

    fn run(&self, on_finish_launching: Box<dyn 'static + FnOnce()>) {
        on_finish_launching();
        while let Ok(message) = self.messages.recv() {
            if matches!(message, Message::Quit) {
                break;
            }
            self.handle(message);
        }
    }

    fn quit(&self) {
        _ = self.sender.send(Message::Quit);
    }

    fn open_window(
        &self,
        handle: AnyWindowHandle,
        _: WindowParams,
    ) -> Result<Box<dyn PlatformWindow>> {
        if self.window.borrow().is_some() {
            bail!("the game has one window");
        }
        let window = Rc::new(WindowState::new(self.surface.get(), self.shared.clone()));
        *self.window.borrow_mut() = Some(window.clone());
        self.handle.set(Some(handle));
        Ok(Box::new(Window(window)))
    }

    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.handle.get()
    }

    fn window_appearance(&self) -> WindowAppearance {
        WindowAppearance::Dark
    }

    fn displays(&self) -> Vec<Rc<dyn PlatformDisplay>> {
        Vec::new()
    }

    fn primary_display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        None
    }

    fn set_cursor_style(&self, style: CursorStyle) {
        *self.shared.cursor.lock() = style;
    }

    fn hide_cursor_until_mouse_moves(&self) {}

    fn is_cursor_visible(&self) -> bool {
        true
    }

    fn should_auto_hide_scrollbars(&self) -> bool {
        true
    }

    fn read_from_clipboard(&self) -> Option<ClipboardItem> {
        let text = self.shared.clipboard.lock().text.clone()?;
        Some(ClipboardItem::new_string(text))
    }

    fn write_to_clipboard(&self, item: ClipboardItem) {
        if let Some(text) = item.text() {
            *self.shared.clipboard.lock() = Clipboard {
                text: Some(text),
                written: true,
            };
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn read_from_primary(&self) -> Option<ClipboardItem> {
        None
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    fn write_to_primary(&self, _: ClipboardItem) {}

    #[cfg(target_os = "macos")]
    fn read_from_find_pasteboard(&self) -> Option<ClipboardItem> {
        None
    }

    #[cfg(target_os = "macos")]
    fn write_to_find_pasteboard(&self, _: ClipboardItem) {}

    fn keyboard_layout(&self) -> Box<dyn PlatformKeyboardLayout> {
        Box::new(KeyboardLayout)
    }

    fn keyboard_mapper(&self) -> Rc<dyn PlatformKeyboardMapper> {
        Rc::new(DummyKeyboardMapper)
    }

    fn thermal_state(&self) -> ThermalState {
        ThermalState::Nominal
    }

    fn prevent_idle_sleep(&self, _: &str) -> Task<Result<ActivityGuard>> {
        Task::ready(Err(anyhow!(UNSUPPORTED)))
    }

    fn app_path(&self) -> Result<PathBuf> {
        bail!(UNSUPPORTED)
    }

    fn path_for_auxiliary_executable(&self, _: &str) -> Result<PathBuf> {
        bail!(UNSUPPORTED)
    }

    fn prompt_for_paths(
        &self,
        _: PathPromptOptions,
    ) -> oneshot::Receiver<Result<Option<Vec<PathBuf>>>> {
        oneshot::channel().1
    }

    fn prompt_for_new_path(
        &self,
        _: &Path,
        _: Option<&str>,
    ) -> oneshot::Receiver<Result<Option<PathBuf>>> {
        oneshot::channel().1
    }

    fn can_select_mixed_files_and_dirs(&self) -> bool {
        false
    }

    fn register_url_scheme(&self, _: &str) -> Task<Result<()>> {
        Task::ready(Err(anyhow!(UNSUPPORTED)))
    }

    fn write_credentials(&self, _: &str, _: &str, _: &[u8]) -> Task<Result<()>> {
        Task::ready(Err(anyhow!(UNSUPPORTED)))
    }

    fn read_credentials(&self, _: &str) -> Task<Result<Option<(String, Vec<u8>)>>> {
        Task::ready(Err(anyhow!(UNSUPPORTED)))
    }

    fn delete_credentials(&self, _: &str) -> Task<Result<()>> {
        Task::ready(Err(anyhow!(UNSUPPORTED)))
    }

    // The rest is up to the game, or never happens in it.
    fn restart(&self, _: Option<PathBuf>, _: Vec<OsString>) {}
    fn activate(&self, _: bool) {}
    fn hide(&self) {}
    fn hide_other_apps(&self) {}
    fn unhide_other_apps(&self) {}
    fn open_url(&self, _: &str) {}
    fn reveal_path(&self, _: &Path) {}
    fn open_with_system(&self, _: &Path) {}
    fn set_menus(&self, _: Vec<Menu>, _: &Keymap) {}
    fn set_dock_menu(&self, _: Vec<MenuItem>, _: &Keymap) {}
    fn on_displays_changed(&self, _: Box<dyn FnMut()>) {}
    fn on_open_urls(&self, _: Box<dyn FnMut(Vec<String>)>) {}
    fn on_quit(&self, _: Box<dyn FnMut() -> bool>) {}
    fn on_reopen(&self, _: Box<dyn FnMut()>) {}
    fn on_system_sleep(&self, _: Box<dyn FnMut()>) {}
    fn on_system_wake(&self, _: Box<dyn FnMut()>) {}
    fn on_app_menu_action(&self, _: Box<dyn FnMut(&dyn Action)>) {}
    fn on_will_open_app_menu(&self, _: Box<dyn FnMut()>) {}
    fn on_validate_app_menu_command(&self, _: Box<dyn FnMut(&dyn Action) -> bool>) {}
    fn on_thermal_state_change(&self, _: Box<dyn FnMut()>) {}
    fn on_keyboard_layout_change(&self, _: Box<dyn FnMut()>) {}
}
