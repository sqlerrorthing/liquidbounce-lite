//! The HUD, and the click GUI: a list of the modules with their settings and an editor for
//! the HUD, over the running game.
//!
//! It is made with [gpui-kit](gpui_component), but there is no window of its own. [`Gui`]
//! runs GPUI on a thread, with the game's input. What GPUI wants to have drawn becomes a
//! [`Frame`], and the game draws it on its own GPU device with the shaders from here:
//!
//! ```text
//! game's thread                          GUI thread
//! key, mouse_button, ... --------------> GPUI's events
//! frame ----------------- tick --------> layout
//!       <---------------- frame -------- rectangles, glyphs, ...
//!       <---------------- changes ------ clicks
//! ```
//!
//! Nothing here touches the JVM, so it is tested without the game. The `minecraft` crate
//! connects both.

mod hud;
mod keys;
mod model;
mod motion;
mod platform;
mod pop;
mod scene;
mod theme;
mod view;

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
use client::hud::{HudState, Picture};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::channel::oneshot;
use gpui::{
    App, AppContext, Application, Capslock, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
    ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, ScrollDelta, ScrollEvent, Styled, TaskExt, Window, WindowOptions, point,
    px, rgba,
};
use gpui_component::Root;
use module::{Bind, DynModule, Input, InputAction, InputDevice, ModuleManager};

use hud::{HudContent, HudModel, HudView};
use model::Actions;
use platform::{GamePlatform, Layer, Message, Pictures, Shared, Surface};
use view::{ClickGui, Command};

pub use gpui::CursorStyle;
pub use hud::components;
pub use pop::{BACKDROP, Pop, Pose};
pub use scene::{FRAGMENT_SHADER, Instance, Kind, PathCurve, Rect, Upload, VERTEX_SHADER};

/// Two clicks within this time and distance are a double click.
const DOUBLE_CLICK: (Duration, f64) = (Duration::from_millis(400), 5.0);

/// How the GUI looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The size, 1 for a normal one.
    pub scale: f32,
    pub accent: gpui::Rgba,
}

impl Look {
    #[must_use]
    pub fn new(scale: f32, accent: configuration::Color) -> Self {
        Self {
            scale,
            accent: rgba(accent.with_alpha(u8::MAX).to_rgba_u32()),
        }
    }
}

/// What the GUI looks like now, for the game to draw with the [shaders](VERTEX_SHADER).
#[derive(Debug)]
pub struct Frame {
    /// The size of the picture, which is transparent where nothing is drawn.
    pub width: u32,
    pub height: u32,
    /// The width and height of the texture with the sprites.
    pub atlas_size: u32,
    /// What has to be written into that texture first: all it needs, if its size changed.
    pub uploads: Vec<Upload>,
    /// What to draw, in this order.
    pub instances: Vec<Instance>,
    /// The outlines of the paths among the instances.
    pub curves: Vec<PathCurve>,
    /// What only the game can draw, over the rest. Only the HUD has these.
    pub pictures: Vec<PlacedPicture>,
}

/// A picture the game draws into the HUD.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedPicture {
    pub picture: Picture,
    /// The left and top edge in pixels.
    pub position: [f32; 2],
    /// The width and height in pixels.
    pub size: f32,
}

/// What the game's thread asks for.
enum Order {
    Menu(Command),
    /// `None` hides the HUD.
    Hud(Option<Box<HudContent>>),
}

struct Click {
    button: MouseButton,
    at: (f64, f64),
    when: Instant,
    count: usize,
}

/// The GUI, as the game's thread sees it. Nothing here waits for the GUI thread.
#[allow(missing_debug_implementations)]
pub struct Gui {
    thread: JoinHandle<()>,
    messages: Sender<Message>,
    orders: UnboundedSender<Order>,
    shared: Arc<Shared>,
    actions: Actions,
    look: Cell<Look>,
    size: Cell<(u32, u32)>,
    surface: Cell<Surface>,
    /// In the picture's pixels.
    mouse: Cell<(f64, f64)>,
    pressed: Cell<Option<MouseButton>>,
    modifiers: Cell<Modifiers>,
    click: RefCell<Option<Click>>,
    /// What the GUI thread knows.
    hud: RefCell<Option<HudContent>>,
    hud_surface: Cell<Surface>,
    /// Stays when the HUD is turned off, as it still pops out.
    hud_scale: Cell<f32>,
}

impl Gui {
    /// Starts the GUI thread. `own` is the module that opens the GUI; the GUI disables it
    /// to be closed.
    ///
    /// # Errors
    /// If the thread cannot be started.
    pub fn start(
        modules: ModuleManager,
        own: Arc<dyn DynModule>,
        look: Look,
    ) -> std::io::Result<Self> {
        let (messages, received) = mpsc::channel();
        let (orders, new_orders) = unbounded();
        let shared = Arc::new(Shared::default());
        let actions = Actions::default();
        let size = (1, 1);
        let surface = surface(size, look.scale);
        let thread = thread::Builder::new()
            .name("liquidbounce-gui".into())
            // Layout and drawing recurse, and debug builds need a lot for it.
            .stack_size(16 << 20)
            .spawn({
                let (messages, shared, actions) =
                    (messages.clone(), shared.clone(), actions.clone());
                move || {
                    let pictures = Pictures::default();
                    let platform = GamePlatform::new(
                        messages,
                        received,
                        shared.clone(),
                        surface,
                        pictures.clone(),
                    );
                    let view = move |hud: Entity<HudModel>, window: &mut _, cx: &mut App| {
                        cx.new(|cx| {
                            ClickGui::new(modules, own, actions, shared, hud, look, window, cx)
                        })
                    };
                    match platform {
                        Ok(platform) => run(platform, new_orders, look, pictures, view),
                        Err(error) => eprintln!("[liquidbounce] cannot start the GUI: {error:#}"),
                    }
                }
            })?;
        Ok(Self {
            thread,
            messages,
            orders,
            shared,
            actions,
            look: Cell::new(look),
            size: Cell::new(size),
            surface: Cell::new(surface),
            mouse: Cell::default(),
            pressed: Cell::default(),
            modifiers: Cell::default(),
            click: RefCell::default(),
            hud: RefCell::default(),
            hud_surface: Cell::new(surface),
            hud_scale: Cell::new(1.0),
        })
    }

    /// Whether the GUI thread is alive. When it is not, it has failed, and the GUI stays as
    /// it is.
    #[must_use]
    pub fn is_running(&self) -> bool {
        !self.thread.is_finished()
    }

    /// Shows the GUI.
    pub fn open(&self) {
        self.pressed.set(None);
        self.command(Command::Open);
        self.request_frame();
    }

    /// Hides the GUI: a frame without instances comes, and no more is drawn. The game still
    /// has the picture from before, for the [animation](Pop) of closing.
    pub fn close(&self) {
        self.command(Command::Close);
        self.shared.capturing.store(false, Ordering::Relaxed);
        self.shared.wants_text.store(false, Ordering::Relaxed);
        self.shared.editing.store(false, Ordering::Relaxed);
        self.request_frame();
    }

    /// To be called for each frame of the game while the GUI is open, with the size of the
    /// game's window. Applies the changes made in the GUI, and has it draw if needed.
    pub fn frame(&self, width: u32, height: u32) {
        if self.size.get() != (width, height) {
            self.size.set((width, height));
            self.resize();
        }
        if self.actions.run() {
            self.command(Command::Applied);
        }
        self.request_frame();
    }

    /// The scale waits for the mouse button to go up, or the slider that changes it would
    /// run away from the mouse.
    pub fn set_look(&self, mut look: Look) {
        if self.pressed.get().is_some() {
            look.scale = self.look.get().scale;
        }
        if self.look.get() != look {
            self.look.set(look);
            self.command(Command::Look(look));
            self.resize();
        }
    }

    /// The newest frame, if there is one that was not taken yet. It has to be drawn, or its
    /// sprites are lost.
    #[must_use]
    pub fn take_frame(&self) -> Option<Frame> {
        self.take(Layer::Menu)
    }

    /// The same for the HUD.
    #[must_use]
    pub fn take_hud_frame(&self) -> Option<Frame> {
        self.take(Layer::Hud)
    }

    fn take(&self, layer: Layer) -> Option<Frame> {
        self.shared.output(layer).frame.lock().take()
    }

    /// To be called once a tick on the game's thread: the components of the HUD read what they
    /// show. `None` hides the HUD.
    pub fn tick_hud(&self, state: Option<HudState>) {
        self.show_hud(state.map(|state| HudContent::read(state, self.is_editing())));
    }

    /// The same between two ticks, while the user may change something at any time. The game is
    /// only read if the elements changed.
    pub fn update_hud(&self, state: Option<HudState>) {
        let content = state.map(|state| match &*self.hud.borrow() {
            Some(last) => last.with_state(state, self.is_editing()),
            None => HudContent::read(state, self.is_editing()),
        });
        self.show_hud(content);
    }

    fn show_hud(&self, content: Option<HudContent>) {
        let mut hud = self.hud.borrow_mut();
        if *hud != content {
            self.order(Order::Hud(content.clone().map(Box::new)));
            *hud = content;
        }
    }

    /// To be called for each frame of the game with the size of its window, before
    /// [`Self::frame`]. Has the HUD draw if needed.
    pub fn hud_frame(&self, width: u32, height: u32) {
        if let Some(hud) = &*self.hud.borrow() {
            self.hud_scale.set(hud.state.scale);
        }
        let scale = self.hud_scale.get();
        let surface = hud_surface((width, height), scale);
        if self.hud_surface.replace(surface) != surface {
            self.send(Message::Resize(Layer::Hud, surface));
        }
        self.request(Layer::Hud);
    }

    /// Whether the HUD is being edited, and should be seen well.
    #[must_use]
    pub fn is_editing(&self) -> bool {
        self.shared.editing.load(Ordering::Relaxed)
    }

    /// Whether a text field is focused.
    #[must_use]
    pub fn wants_text(&self) -> bool {
        self.shared.wants_text.load(Ordering::Relaxed)
    }

    /// Whether the next key becomes the bind of a module.
    #[must_use]
    pub fn is_capturing(&self) -> bool {
        self.shared.capturing.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn cursor(&self) -> CursorStyle {
        *self.shared.cursor.lock()
    }

    /// Gives the GUI the content of the game's clipboard.
    pub fn set_clipboard(&self, text: String) {
        self.shared.clipboard.lock().text = Some(text);
    }

    /// What the GUI has copied since the last call.
    pub fn take_copied(&self) -> Option<String> {
        let mut clipboard = self.shared.clipboard.lock();
        std::mem::take(&mut clipboard.written)
            .then(|| clipboard.text.clone())
            .flatten()
    }

    /// The mouse is at this pixel of the picture.
    pub fn mouse_move(&self, x: f64, y: f64) {
        if self.mouse.replace((x, y)) != (x, y) {
            self.input(PlatformInput::MouseMove(MouseMoveEvent {
                position: self.position(),
                pressed_button: self.pressed.get(),
                modifiers: self.modifiers.get(),
            }));
        }
    }

    /// A key or mouse button, with SDL's code and set of modifiers.
    pub fn button(&self, input: Input, modifiers: i32) {
        if self.is_capturing() {
            if input.action == InputAction::Press {
                self.capture(input);
            }
            return;
        }
        let modifiers = keys::modifiers(modifiers);
        if self.modifiers.replace(modifiers) != modifiers {
            self.input(PlatformInput::ModifiersChanged(ModifiersChangedEvent {
                modifiers,
                capslock: Capslock::default(),
            }));
        }
        match input.device {
            InputDevice::Keyboard => self.key(input, modifiers),
            InputDevice::Mouse => self.mouse_button(input, modifiers),
        }
    }

    /// Typed text.
    pub fn text(&self, text: String) {
        self.send(Message::Text(text));
    }

    /// The mouse wheel, in lines; up and left are positive.
    #[allow(clippy::cast_possible_truncation)]
    pub fn scroll(&self, x: f64, y: f64) {
        self.input(PlatformInput::Scroll(ScrollEvent {
            position: self.position(),
            delta: ScrollDelta::Lines(point(x as f32, y as f32)),
            modifiers: self.modifiers.get(),
            ..ScrollEvent::default()
        }));
    }

    fn key(&self, input: Input, modifiers: Modifiers) {
        if keys::is_modifier(input.key) {
            return;
        }
        let keystroke = Keystroke {
            modifiers,
            key: keys::name(input.key),
            key_char: None,
        };
        self.input(match input.action {
            InputAction::Release => PlatformInput::KeyUp(KeyUpEvent { keystroke }),
            action => PlatformInput::KeyDown(KeyDownEvent {
                keystroke,
                is_held: action == InputAction::Repeat,
                prefer_character_input: false,
            }),
        });
    }

    fn mouse_button(&self, input: Input, modifiers: Modifiers) {
        let Some(button) = keys::mouse_button(input.key) else {
            return;
        };
        let position = self.position();
        if input.action == InputAction::Release {
            self.pressed.set(None);
            let click_count = self.click.borrow().as_ref().map_or(1, |click| click.count);
            self.input(PlatformInput::MouseUp(MouseUpEvent {
                button,
                position,
                modifiers,
                click_count,
            }));
        } else {
            self.pressed.set(Some(button));
            self.input(PlatformInput::MouseDown(MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: self.count_click(button),
                first_mouse: false,
            }));
        }
    }

    fn count_click(&self, button: MouseButton) -> usize {
        let (at, when) = (self.mouse.get(), Instant::now());
        let mut last = self.click.borrow_mut();
        let count = last
            .as_ref()
            .filter(|last| {
                last.button == button
                    && when - last.when < DOUBLE_CLICK.0
                    && (last.at.0 - at.0).hypot(last.at.1 - at.1) < DOUBLE_CLICK.1
            })
            .map_or(1, |last| last.count + 1);
        *last = Some(Click {
            button,
            at,
            when,
            count,
        });
        count
    }

    /// Makes `input` the bind that was asked for. Escape and Delete remove the bind, and
    /// the left mouse button only stops waiting: it is what the GUI is used with.
    fn capture(&self, input: Input) {
        self.shared.capturing.store(false, Ordering::Relaxed);
        self.command(match (input.device, input.key) {
            (InputDevice::Mouse, module::keys::MOUSE_LEFT) => Command::KeepBind,
            (
                InputDevice::Keyboard,
                module::keys::ESCAPE | module::keys::DELETE | module::keys::BACKSPACE,
            ) => Command::Bind(Bind::NONE),
            (device, key) => Command::Bind(Bind {
                device,
                key,
                ..Bind::NONE
            }),
        });
    }

    fn resize(&self) {
        let surface = surface(self.size.get(), self.look.get().scale);
        self.surface.set(surface);
        self.send(Message::Resize(Layer::Menu, surface));
    }

    /// The mouse in the GUI's logical pixels.
    #[allow(clippy::cast_possible_truncation)]
    fn position(&self) -> Point<Pixels> {
        let (x, y) = self.mouse.get();
        let scale = self.surface.get().scale;
        point(px(x as f32 / scale), px(y as f32 / scale))
    }

    fn request_frame(&self) {
        self.request(Layer::Menu);
    }

    fn request(&self, layer: Layer) {
        let output = self.shared.output(layer);
        if !output.requested.swap(true, Ordering::AcqRel) {
            self.send(Message::Frame(layer));
        }
    }

    fn input(&self, input: PlatformInput) {
        self.send(Message::Input(input));
    }

    // Both fail only if the GUI thread is gone, see `is_running`.
    fn send(&self, message: Message) {
        _ = self.messages.send(message);
    }

    fn command(&self, command: Command) {
        self.order(Order::Menu(command));
    }

    fn order(&self, order: Order) {
        _ = self.orders.unbounded_send(order);
    }
}

/// Chooses the scale: the same size on every screen, as long as the GUI fits.
#[allow(clippy::cast_precision_loss)]
fn surface((width, height): (u32, u32), scale: f32) -> Surface {
    const MARGIN: f32 = 24.0;
    let fits = (width as f32 / (view::MIN_SIZE.0 + MARGIN))
        .min(height as f32 / (view::MIN_SIZE.1 + MARGIN));
    let normal = (height as f32 / 1080.0).max(1.0);
    Surface {
        width,
        height,
        // Below a half nothing can be read anyway.
        scale: (normal * scale).min(fits).max(0.5),
    }
}

/// The HUD has the same size on every screen, too, but may be cut off by a small one.
#[allow(clippy::cast_precision_loss)]
fn hud_surface((width, height): (u32, u32), scale: f32) -> Surface {
    Surface {
        width,
        height,
        scale: (height as f32 / 1080.0).max(0.6) * scale,
    }
}

fn run(
    platform: GamePlatform,
    mut orders: UnboundedReceiver<Order>,
    look: Look,
    pictures: Pictures,
    view: impl FnOnce(Entity<HudModel>, &mut Window, &mut App) -> Entity<ClickGui> + 'static,
) {
    Application::with_platform(std::rc::Rc::new(platform))
        .with_assets(theme::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            let hud = cx.new(|cx| HudModel::new(look, cx));
            let (opened, gui) = oneshot::channel();
            let model = hud.clone();
            let window = cx.open_window(WindowOptions::default(), |window, cx| {
                let view = view(model, window, cx);
                _ = opened.send(view.clone());
                // The game is behind it.
                cx.new(|cx| Root::new(view, window, cx).bg(gpui::transparent_black()))
            });
            let model = hud.clone();
            let hud_window = cx.open_window(WindowOptions::default(), |_, cx| {
                cx.new(|cx| HudView::new(model, pictures, cx))
            });
            cx.spawn(async move |cx| -> Result<()> {
                let (window, gui) = (window.await?, gui.await?);
                hud_window.await?;
                while let Some(order) = orders.next().await {
                    match order {
                        Order::Menu(command) => window.update(cx, |_, window, cx| {
                            gui.update(cx, |gui, cx| gui.handle(command, window, cx));
                        })?,
                        Order::Hud(content) => cx.update(|cx| {
                            hud.update(cx, |hud, cx| hud.set_content(content.map(|it| *it), cx));
                        }),
                    }
                }
                Ok(())
            })
            .detach_and_log_err(cx);
        });
}
