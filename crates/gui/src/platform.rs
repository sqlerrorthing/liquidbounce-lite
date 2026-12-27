//! What GPUI runs on: the game instead of an operating system.
//!
//! There are two windows, both as large as the game's: the click GUI and the HUD below it.
//! The game's thread sends [`Message`]s
//! with input and a tick for each of its frames; a thread of its own runs GPUI and leaves
//! what is to be drawn in [`Shared`].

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

use crate::scene::Posed;
use crate::{Frame, PlacedPicture};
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
    Resize(Layer, Surface),
    /// The game is about to draw a frame.
    Frame(Layer),
    Quit,
}

/// The windows, in the order they are opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// The click GUI, which gets all input.
    Menu,
    Hud,
}

/// The size of the game's window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Surface {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// Pixels in one logical pixel of the GUI.
    pub(crate) scale: f32,
}

/// What both threads use.
#[derive(Default)]
pub(crate) struct Shared {
    /// For each [`Layer`].
    pub(crate) outputs: [Output; 2],
    /// Whether the HUD is being edited.
    pub(crate) editing: AtomicBool,
    /// Whether a text field is focused.
    pub(crate) wants_text: AtomicBool,
    /// Whether the next key becomes the bind of a module.
    pub(crate) capturing: AtomicBool,
    pub(crate) cursor: Mutex<CursorStyle>,
    pub(crate) clipboard: Mutex<Clipboard>,
}

/// What comes out of a window.
#[derive(Default)]
pub(crate) struct Output {
    /// The newest one that the game did not take yet.
    pub(crate) frame: Mutex<Option<Frame>>,
    /// Whether a [`Message::Frame`] waits to be handled; a second one would be pointless.
    pub(crate) requested: AtomicBool,
}

impl Shared {
    pub(crate) fn output(&self, layer: Layer) -> &Output {
        &self.outputs[layer as usize]
    }
}

/// What the view of the HUD has painted last beside its scene.
#[derive(Clone, Default)]
pub(crate) struct Pictures(Rc<RefCell<Painted>>);

#[derive(Default)]
struct Painted {
    /// What the game draws.
    pictures: Vec<PlacedPicture>,
    /// Those of the [marks](crate::scene::mark) in the scene.
    poses: Vec<Posed>,
    /// Whether the last one is for what is painted now.
    is_posed: bool,
}

impl Pictures {
    pub(crate) fn clear(&self) {
        self.0.take();
    }

    pub(crate) fn push(&self, mut picture: PlacedPicture) {
        let mut painted = self.0.borrow_mut();
        if let Some(posed) = painted.poses.last().filter(|_| painted.is_posed) {
            posed.picture(&mut picture);
        }
        painted.pictures.push(picture);
    }

    /// What is painted from now on has this pose. Returns its number.
    pub(crate) fn start_pose(&self, posed: Posed) -> usize {
        let mut painted = self.0.borrow_mut();
        painted.is_posed = true;
        painted.poses.push(posed);
        painted.poses.len() - 1
    }

    pub(crate) fn end_pose(&self) {
        self.0.borrow_mut().is_posed = false;
    }

    fn get(&self) -> Vec<PlacedPicture> {
        self.0.borrow().pictures.clone()
    }

    fn with_poses<T>(&self, f: impl FnOnce(&[Posed]) -> T) -> T {
        f(&self.0.borrow().poses)
    }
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
    pictures: Pictures,
    /// For each [`Layer`].
    surfaces: [Cell<Surface>; 2],
    windows: RefCell<Vec<Rc<WindowState>>>,
    handle: Cell<Option<AnyWindowHandle>>,
}

impl GamePlatform {
    /// The calling thread becomes the GUI thread.
    pub(crate) fn new(
        sender: Sender<Message>,
        messages: Receiver<Message>,
        shared: Arc<Shared>,
        surface: Surface,
        pictures: Pictures,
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
            pictures,
            surfaces: [Cell::new(surface), Cell::new(surface)],
            windows: RefCell::default(),
            handle: Cell::default(),
        })
    }

    fn window(&self, layer: Layer) -> Option<Rc<WindowState>> {
        self.windows.borrow().get(layer as usize).cloned()
    }

    fn handle(&self, message: Message) {
        match message {
            Message::Task(task) => _ = task.run(),
            Message::Input(input) => {
                if let Some(window) = self.window(Layer::Menu) {
                    window.input(input);
                }
            }
            Message::Text(text) => {
                if let Some(window) = self.window(Layer::Menu) {
                    window.text(&text);
                }
            }
            Message::Resize(layer, surface) => {
                self.surfaces[layer as usize].set(surface);
                if let Some(window) = self.window(layer) {
                    window.resize(surface);
                }
            }
            Message::Frame(layer) => {
                // Before drawing: what comes after this has to be drawn again.
                let output = self.shared.output(layer);
                output.requested.store(false, Ordering::Release);
                if let Some(window) = self.window(layer) {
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
        let mut windows = self.windows.borrow_mut();
        let (layer, pictures) = match windows.len() {
            0 => {
                self.handle.set(Some(handle));
                (Layer::Menu, Pictures::default())
            }
            1 => (Layer::Hud, self.pictures.clone()),
            _ => bail!("the game has two windows"),
        };
        let surface = self.surfaces[layer as usize].get();
        let shared = self.shared.clone();
        let window = Rc::new(WindowState::new(layer, surface, shared, pictures));
        windows.push(window.clone());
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
