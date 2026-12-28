//! Shows the [`gui`] in the game while the [`ClickGui`] module is enabled.
//!
//! The game knows it as a screen of its own class, which frees the mouse and stops the
//! player from walking. The class is made here, and its methods do nothing: what it draws
//! comes from a [mixin](crate::mixins::client::gui::ClickGuiScreenMixin), like everything else.
//!
//! All of this runs on the game's thread.

mod renderer;

use std::cell::{Cell, OnceCell, RefCell};
use std::time::Instant;

use client::Client;
use client::modules::render::ClickGui;
use gui::{CursorStyle, Gui, Look, Pop, Pose};
use module::{Input, InputAction, InputDevice, ModuleHandle, keys};
use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy, Insn, Opcode};
use patchit::jni::objects::JClass;
use patchit::jni::{jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Error, Result};

use crate::com::mojang::blaze3d::platform::Window;
use crate::com::mojang::blaze3d::platform::cursor::CursorTypes;
use crate::hud::HudLayer;
use crate::java::define_class;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::gui::screens::Screen;

pub(crate) use renderer::Renderer;

/// SDL's modifiers of a shortcut: Ctrl, or Cmd on a Mac.
const SHORTCUT: i32 = if cfg!(target_os = "macos") {
    0x0C00
} else {
    0x00C0
};

thread_local! {
    static OVERLAY: OnceCell<Option<Overlay>> = const { OnceCell::new() };
}

/// Calls `f` with the GUI, which is started by the first call. Does nothing if that
/// failed.
pub(crate) fn with(f: impl FnOnce(&Overlay) -> Result<()>) -> Result<()> {
    OVERLAY.with(|overlay| match overlay.get_or_init(Overlay::start) {
        Some(overlay) => f(overlay),
        None => Ok(()),
    })
}

/// Tells handlers about a key or mouse button with `post`, which gets whether a screen is
/// open, and then the GUI, if that is the screen.
pub(crate) fn input(
    env: &mut Env,
    minecraft: &Minecraft,
    input: Input,
    modifiers: i32,
    post: impl FnOnce(bool),
) -> Result<()> {
    let screen = minecraft.gui(env)?.screen(env)?;
    // A handler may open the GUI, which must not get the same key then.
    let mut is_shown = false;
    with(|overlay| {
        is_shown = overlay.is_shown(env, &screen)?;
        Ok(())
    })?;
    post(!screen.is_null());
    if is_shown {
        with(|overlay| overlay.input(env, minecraft, input, modifiers))?;
    }
    Ok(())
}

/// Whether the GUI is the screen that shows.
pub(crate) fn is_shown() -> bool {
    OVERLAY.with(|overlay| {
        let overlay = overlay.get().and_then(Option::as_ref);
        overlay.is_some_and(|overlay| overlay.is_open() && !overlay.is_covered.get())
    })
}

pub(crate) struct Overlay {
    pub(crate) hud: HudLayer,
    module: ModuleHandle<ClickGui>,
    gui: Gui,
    class: OnceCell<Global<JClass<'static>>>,
    /// The game's screen while the GUI is open.
    screen: RefCell<Option<Global<Screen<'static>>>>,
    /// Made when there is something to draw. An error if it has failed.
    renderer: RefCell<Result<Option<Renderer>, ()>>,
    /// Goes on for a moment when the screen is gone.
    pop: Cell<Pop>,
    /// How much of the HUD's editor there is, from 0 to 1, and when that was.
    editing: Cell<(f32, Option<Instant>)>,
    /// Whether a screen that is not ours shows.
    is_covered: Cell<bool>,
    /// Whether the game was asked for typed text.
    typing: Cell<bool>,
}

fn look(module: &ModuleHandle<ClickGui>) -> Option<Look> {
    let module = module.read()?;
    Some(Look::new(module.scale, module.accent))
}

impl Overlay {
    fn start() -> Option<Self> {
        let modules = Client::get().modules();
        let module = modules.get::<ClickGui>()?;
        let look = look(&module)?;
        match Gui::start(modules.clone(), module.as_dyn(), look) {
            Ok(gui) => Some(Self {
                hud: HudLayer::default(),
                editing: Cell::default(),
                module,
                gui,
                class: OnceCell::new(),
                screen: RefCell::default(),
                renderer: RefCell::new(Ok(None)),
                pop: Cell::default(),
                is_covered: Cell::default(),
                typing: Cell::default(),
            }),
            Err(error) => {
                eprintln!("[liquidbounce] cannot start the GUI: {error}");
                None
            }
        }
    }

    /// Opens or closes the screen to match the module. Called for every frame.
    pub(crate) fn sync(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        let game_gui = minecraft.gui(env)?;
        if game_gui.is_null() {
            // The game is still starting.
            return Ok(());
        }
        self.fade();
        self.hud.frame(env, minecraft, &self.gui, self.is_open())?;
        let module = self.module.as_dyn();
        if !self.gui.is_running() {
            // It could not be closed.
            module.disable();
        }
        let screen = game_gui.screen(env)?;
        let is_shown = self.is_shown(env, &screen)?;
        self.is_covered.set(!is_shown && !screen.is_null());
        match (module.is_enabled(), is_shown) {
            (true, true) => self.frame(env, minecraft)?,
            // Another screen has taken over, like the one after a death.
            (true, false) if self.is_open() => {
                self.closed();
                module.disable();
            }
            (true, false) => {
                let can_open = screen.is_null()
                    && game_gui.overlay(env)?.is_null()
                    && !minecraft.player(env)?.is_null();
                if can_open {
                    let screen = self.new_screen(env)?;
                    *self.screen.borrow_mut() = Some(env.new_global_ref(&screen)?);
                    game_gui.set_screen(env, &screen)?;
                    self.gui.open();
                }
            }
            (false, true) => {
                // The player is in control again at once; the picture still pops out.
                self.closed();
                game_gui.set_screen(env, Screen::null())?;
            }
            (false, false) if self.is_open() => self.closed(),
            (false, false) => {}
        }
        Ok(())
    }

    fn is_open(&self) -> bool {
        self.screen.borrow().is_some()
    }

    fn closed(&self) {
        let mut pop = self.pop.get();
        if self.gui.is_editing() {
            // The outlines have to stay around the elements of the HUD.
            pop.fade_out(Instant::now());
        } else {
            pop.set_open(false, Instant::now());
        }
        self.pop.set(pop);
        self.gui.close();
        self.typing.set(false);
        *self.screen.borrow_mut() = None;
    }

    /// The game is neither dim nor blurred while the HUD is edited.
    fn fade(&self) {
        const SECONDS: f32 = 0.15;
        let now = Instant::now();
        let (shown, last) = self.editing.get();
        if !self.is_open() {
            // It stays as it was until the picture is gone.
            let is_visible = self.pop.get().pose(now).is_some();
            self.editing
                .set((if is_visible { shown } else { 0.0 }, None));
            return;
        }
        let target = if self.gui.is_editing() { 1.0 } else { 0.0 };
        let step = last.map_or(0.0, |last| (now - last).as_secs_f32() / SECONDS);
        let shown = if shown < target {
            (shown + step).min(target)
        } else {
            (shown - step).max(target)
        };
        self.editing.set((shown, Some(now)));
    }

    fn is_shown(&self, env: &mut Env, screen: &Screen) -> Result<bool> {
        match &*self.screen.borrow() {
            Some(ours) => Ok(env.is_same_object(ours, screen)?),
            None => Ok(false),
        }
    }

    fn new_screen<'local>(&self, env: &mut Env<'local>) -> Result<Screen<'local>> {
        let class = match self.class.get() {
            Some(class) => class,
            None => {
                let class = define_screen(env)?;
                let class = env.new_global_ref(class)?;
                self.class.get_or_init(|| class)
            }
        };
        let screen = env.new_object(class, jni_sig!(jni = patchit::jni, "()V"), &[])?;
        Ok(env.cast_local::<Screen>(screen)?)
    }

    fn frame(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        if let Some(look) = look(&self.module) {
            self.gui.set_look(look);
        }
        let window = minecraft.get_window(env)?;
        let (width, height) = picture_size(env, &window)?;
        self.gui.frame(width, height);

        self.move_mouse(env, minecraft)?;

        if let Some(text) = self.gui.take_copied() {
            let text = env.new_string(text)?;
            minecraft.keyboard_handler(env)?.set_clipboard(env, &text)?;
        }

        let typing = self.gui.wants_text();
        if self.typing.replace(typing) != typing
            && let Some(screen) = &*self.screen.borrow()
        {
            let manager = minecraft.text_input_manager(env)?;
            if typing {
                manager.start_text_input(env, screen)?;
            } else {
                manager.stop_text_input_object(env, screen)?;
            }
        }
        Ok(())
    }

    /// Tells the GUI where the mouse is.
    fn move_mouse(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        let window = minecraft.get_window(env)?;
        // The mouse is in the window's units, which differ from pixels on some screens.
        let mouse = minecraft.mouse_handler(env)?;
        let units = (
            window.get_screen_width(env)?,
            window.get_screen_height(env)?,
        );
        let pixels = (window.get_width(env)?, window.get_height(env)?);
        let scaled = |at: f64, pixels: i32, units: i32| at * f64::from(pixels) / f64::from(units);
        let (x, y) = (mouse.xpos(env)?, mouse.ypos(env)?);
        if units.0 > 0 && units.1 > 0 {
            self.gui
                .mouse_move(scaled(x, pixels.0, units.0), scaled(y, pixels.1, units.1));
        }
        Ok(())
    }

    pub(crate) fn tick_hud(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        self.hud.tick(env, minecraft, &self.gui)
    }

    pub(crate) fn draw_hud(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        self.hud.draw(env, graphics, &self.gui)
    }

    /// Draws the GUI over everything.
    pub(crate) fn draw(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        self.try_render(env, graphics);
        if self.renderer.borrow().is_err() {
            self.module.as_dyn().disable();
            return Ok(());
        }

        let cursor = match self.gui.cursor() {
            CursorStyle::IBeam => CursorTypes::ibeam(env)?,
            CursorStyle::PointingHand | CursorStyle::OpenHand | CursorStyle::ClosedHand => {
                CursorTypes::pointing_hand(env)?
            }
            CursorStyle::Crosshair => CursorTypes::crosshair(env)?,
            CursorStyle::ResizeLeftRight | CursorStyle::ResizeColumn => {
                CursorTypes::resize_ew(env)?
            }
            CursorStyle::ResizeUpDown | CursorStyle::ResizeRow => CursorTypes::resize_ns(env)?,
            CursorStyle::OperationNotAllowed => CursorTypes::not_allowed(env)?,
            _ => CursorTypes::arrow(env)?,
        };
        graphics.request_cursor(env, &cursor)?;
        Ok(())
    }

    fn try_render(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) {
        if let Err(error) = self.render(env, graphics) {
            // Without the GUI the game goes on; with an exception it would not. The module
            // stays off, as a screen that shows nothing would only take the mouse.
            env.exception_describe();
            env.exception_clear();
            eprintln!("[liquidbounce] cannot draw the GUI: {error}");
            *self.renderer.borrow_mut() = Err(());
        }
    }

    fn render(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        let mut renderer = self.renderer.borrow_mut();
        let Ok(renderer) = &mut *renderer else {
            return Ok(());
        };
        let renderer = match renderer {
            Some(renderer) => renderer,
            None => renderer.insert(Renderer::new(env, "ClickGUI")?),
        };
        if let Some(frame) = self.gui.take_frame() {
            let has_picture = renderer.draw(env, &frame)?;
            // Not before there is something to see, or the start would be missing.
            if has_picture && self.is_open() {
                let mut pop = self.pop.get();
                pop.set_open(true, Instant::now());
                self.pop.set(pop);
            }
        }
        match self.pop.get().pose(Instant::now()) {
            Some(Pose { scale, opacity }) => {
                let editing = self.editing.get().0;
                Renderer::dim(env, graphics, opacity * (1.0 - editing))?;
                renderer.show(env, graphics, scale, opacity)
            }
            None => Ok(()),
        }
    }

    /// Draws what is still to be seen of the GUI after its screen was closed.
    pub(crate) fn draw_closing(
        &self,
        env: &mut Env,
        graphics: &GuiGraphicsExtractor,
    ) -> Result<()> {
        if self.is_open() || self.pop.get().pose(Instant::now()).is_none() {
            return Ok(());
        }
        graphics.next_stratum(env)?;
        let minecraft = Minecraft::get_instance(env)?;
        // Ticks, packets and other mods may have opened a screen since `sync`.
        let screen = minecraft.gui(env)?.screen(env)?;
        self.is_covered.set(!screen.is_null());
        // The game can blur only once for each frame, and another screen does it too.
        if self.blurs() && !self.is_covered.get() {
            let options = minecraft.options(env)?;
            if options.get_menu_background_blurriness(env)? >= 1 {
                graphics.blur_before_this_stratum(env)?;
                graphics.next_stratum(env)?;
            }
        }
        self.try_render(env, graphics);
        Ok(())
    }

    /// How much the game blurs behind menus, instead of `normal`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub(crate) fn blurriness(&self, normal: i32) -> i32 {
        let is_popping = self.is_open() || !self.is_covered.get();
        match self.pop.get().pose(Instant::now()) {
            Some(pose) if is_popping => {
                (normal as f32 * pose.opacity * (1.0 - self.editing.get().0)).ceil() as i32
            }
            // It is about to pop in.
            None if self.is_open() => 0,
            _ => normal,
        }
    }

    /// Whether the game should be blurred behind the GUI.
    pub(crate) fn blurs(&self) -> bool {
        self.module.read().is_some_and(|module| module.blur)
    }

    /// A key or mouse button went down or up while the GUI was the open screen.
    fn input(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        input: Input,
        modifiers: i32,
    ) -> Result<()> {
        // The key that opened the GUI closes it, unless it is needed to type. Releases have
        // reached the binds already.
        let is_own = self.module.as_dyn().bind().matches(&input);
        let is_free = !self.gui.wants_text() && !self.gui.is_capturing();
        if input.action != InputAction::Release && is_own && is_free {
            Client::get().modules().handle_input(input);
        }
        let is_paste = input.device == InputDevice::Keyboard
            && input.key == keys::V
            && input.action != InputAction::Release
            && modifiers & SHORTCUT != 0;
        if is_paste {
            let text = minecraft.keyboard_handler(env)?.get_clipboard(env)?;
            if !text.is_null() {
                self.gui.set_clipboard(text.try_to_string(env)?);
            }
        }
        if input.device == InputDevice::Mouse {
            // It may have moved since the last frame.
            self.move_mouse(env, minecraft)?;
        }
        self.gui.button(input, modifiers);
        Ok(())
    }

    pub(crate) fn text(&self, env: &mut Env, text: &JString) -> Result<()> {
        if self.is_open() && !text.is_null() {
            self.gui.text(text.try_to_string(env)?);
        }
        Ok(())
    }

    pub(crate) fn scroll(&self, x: f64, y: f64) {
        if self.is_open() {
            self.gui.scroll(x, y);
        }
    }
}

/// The size of the game's GUI in pixels. Rounding to its scale can make it a bit larger
/// than the window; a picture of the window's size would be stretched.
pub(crate) fn picture_size(env: &mut Env, window: &Window) -> Result<(u32, u32)> {
    let scale = window.get_gui_scale(env)?;
    let width = window.get_gui_scaled_width(env)?.saturating_mul(scale);
    let height = window.get_gui_scaled_height(env)?.saturating_mul(scale);
    Ok((
        u32::try_from(width).unwrap_or(0),
        u32::try_from(height).unwrap_or(0),
    ))
}

/// Makes `class ClickGuiScreen extends Screen` next to the game's classes.
fn define_screen<'local>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    const SCREEN: &str = "net/minecraft/client/gui/screens/Screen";
    const COMPONENT: &str = "net/minecraft/network/chat/Component";
    const PUBLIC: AccessFlags = AccessFlags::PUBLIC;
    const EXTRACT: &str = "(Lnet/minecraft/client/gui/GuiGraphicsExtractor;IIF)V";

    let bytes = ClassBuilder::new("liquidbounce/ClickGuiScreen")
        .super_class(SCREEN)
        .method(PUBLIC, "<init>", "()V", |code| {
            code.aload(0)
                .emit(Insn::Method {
                    op: Opcode::Invokestatic,
                    owner: COMPONENT.into(),
                    name: "empty".into(),
                    desc: "()Lnet/minecraft/network/chat/MutableComponent;".into(),
                    interface: true,
                })
                .invokespecial(
                    SCREEN,
                    "<init>",
                    "(Lnet/minecraft/network/chat/Component;)V",
                )
                .return_();
        })
        .method(PUBLIC, "isPauseScreen", "()Z", |code| {
            code.iconst(0).ireturn();
        })
        // The GUI handles Escape, and every other key.
        .method(PUBLIC, "shouldCloseOnEsc", "()Z", |code| {
            code.iconst(0).ireturn();
        })
        .method(
            PUBLIC,
            "keyPressed",
            "(Lnet/minecraft/client/input/KeyEvent;)Z",
            |code| {
                code.iconst(1).ireturn();
            },
        )
        .method(PUBLIC, "extractBackground", EXTRACT, |code| {
            code.return_();
        })
        .method(PUBLIC, "extractRenderState", EXTRACT, |code| {
            code.return_();
        })
        .to_bytes(&Hierarchy::new())
        .map_err(|error| Error::msg(format!("cannot make the GUI's screen: {error}")))?;
    define_class(
        env,
        jni_str!(jni = patchit::jni, "liquidbounce/ClickGuiScreen"),
        &bytes,
    )
}
