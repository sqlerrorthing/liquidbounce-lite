//! Shows the [`gui`] in the game while the [`ClickGui`] module is enabled.
//!
//! The game knows it as a screen of its own class, which frees the mouse and stops the
//! player from walking. The class is made here, and its methods do nothing: what it draws
//! comes from a [mixin](crate::mixins::ClickGuiScreenMixin), like everything else.
//!
//! All of this runs on the game's thread.

use std::cell::{Cell, OnceCell, RefCell};

use client::Client;
use client::modules::ClickGui;
use gui::{CursorStyle, Gui, Look, Update};
use module::{Input, InputAction, InputDevice, ModuleHandle, keys};
use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy, Insn, Opcode};
use patchit::jni::objects::JClass;
use patchit::jni::{jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Error, Result};

use crate::com::mojang::blaze3d::platform::Window;
use crate::com::mojang::blaze3d::platform::cursor::CursorTypes;
use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::gui::screens::Screen;
use crate::net::minecraft::client::renderer::RenderPipelines;
use crate::net::minecraft::client::renderer::texture::{AbstractTexture, DynamicTexture};
use crate::net::minecraft::resources::Identifier;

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

/// The picture on the GPU.
struct Texture {
    id: Global<Identifier<'static>>,
    texture: Global<DynamicTexture<'static>>,
    size: (u32, u32),
}

pub(crate) struct Overlay {
    module: ModuleHandle<ClickGui>,
    gui: Gui,
    class: OnceCell<Global<JClass<'static>>>,
    /// The game's screen while the GUI is open.
    screen: RefCell<Option<Global<Screen<'static>>>>,
    texture: RefCell<Option<Texture>>,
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
                module,
                gui,
                class: OnceCell::new(),
                screen: RefCell::default(),
                texture: RefCell::default(),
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
        let module = self.module.as_dyn();
        if !self.gui.is_running() {
            // It could not be closed.
            module.disable();
        }
        let screen = game_gui.screen(env)?;
        match (module.is_enabled(), self.is_shown(env, &screen)?) {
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
        self.gui.close();
        self.typing.set(false);
        *self.screen.borrow_mut() = None;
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

    /// Draws the picture over everything.
    pub(crate) fn draw(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        if let Some(result) = self.gui.take_update(|update| self.upload(env, &update)) {
            result?;
        }
        let texture = self.texture.borrow();
        let Some(Texture { id, size, .. }) = &*texture else {
            return Ok(());
        };
        let pipeline = RenderPipelines::gui_textured_premultiplied_alpha(env)?;
        let (width, height) = (graphics.gui_width(env)?, graphics.gui_height(env)?);
        let (columns, rows) = (int(size.0), int(size.1));
        graphics.blit_render_pipeline_identifier_int_int_float_float_int_int_int_int_int_int(
            env, &pipeline, id, 0, 0, 0.0, 0.0, width, height, columns, rows, columns, rows,
        )?;

        let cursor = match self.gui.cursor() {
            CursorStyle::IBeam => CursorTypes::ibeam(env)?,
            CursorStyle::PointingHand | CursorStyle::OpenHand | CursorStyle::ClosedHand => {
                CursorTypes::pointing_hand(env)?
            }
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

    fn upload(&self, env: &mut Env, update: &Update<'_>) -> Result<()> {
        let size = (update.width, update.height);
        let mut texture = self.texture.borrow_mut();
        let texture = match &mut *texture {
            Some(texture) if texture.size == size => texture,
            // The update that comes with a new size has the whole picture.
            texture => texture.insert(Texture::new(env, size)?),
        };
        let texture = AsRef::<AbstractTexture>::as_ref(&*texture.texture).get_texture(env)?;
        // SAFETY: the pixels outlive the buffer, which the game reads only during the call
        // below: both of its renderers copy what they are given.
        let pixels = unsafe {
            env.new_direct_byte_buffer(update.pixels.as_ptr().cast_mut(), update.pixels.len())?
        };
        let area = update.area;
        RenderSystem::get_device(env)?
            .create_command_encoder(env)?
            .write_to_texture_gpu_texture_byte_buffer_int_int_int_int_int_int(
                env,
                &texture,
                &pixels,
                0,
                0,
                int(area.left),
                int(area.top),
                int(area.width()),
                int(area.height()),
            )?;
        Ok(())
    }

    /// Whether the game should be blurred behind the GUI.
    pub(crate) fn blurs(&self) -> bool {
        self.module.read().is_some_and(|module| module.blur)
    }

    /// A key or mouse button went down or up.
    pub(crate) fn input(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        input: Input,
        modifiers: i32,
    ) -> Result<()> {
        let modules = Client::get().modules();
        let game_gui = minecraft.gui(env)?;
        let screen = game_gui.screen(env)?;
        if !self.is_shown(env, &screen)? {
            // Releases always count, or a module could stay enabled that a key holds.
            if input.action == InputAction::Release || screen.is_null() {
                modules.handle_input(input);
            }
            return Ok(());
        }

        // The key that opened the GUI closes it, unless it is needed to type.
        let is_own = self.module.as_dyn().bind().matches(&input);
        let is_free = !self.gui.wants_text() && !self.gui.is_capturing();
        if input.action == InputAction::Release || is_own && is_free {
            modules.handle_input(input);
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

impl Texture {
    fn new(env: &mut Env, size: (u32, u32)) -> Result<Self> {
        let label = env.new_string("LiquidBounce ClickGUI")?;
        let texture =
            DynamicTexture::new_string_int_int_bool(env, &label, int(size.0), int(size.1), false)?;
        let (namespace, path) = (
            env.new_string("liquidbounce")?,
            env.new_string("click_gui")?,
        );
        let id = Identifier::from_namespace_and_path(env, &namespace, &path)?;
        // Closes the one that had the name before.
        Minecraft::get_instance(env)?
            .get_texture_manager(env)?
            .register(env, &id, &texture)?;
        Ok(Self {
            id: env.new_global_ref(&id)?,
            texture: env.new_global_ref(&texture)?,
            size,
        })
    }
}

#[allow(clippy::cast_possible_wrap)]
const fn int(size: u32) -> i32 {
    size as i32
}

/// The size of the game's GUI in pixels. Rounding to its scale can make it a bit larger
/// than the window; a picture of the window's size would be stretched.
fn picture_size(env: &mut Env, window: &Window) -> Result<(u32, u32)> {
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
    let minecraft = Minecraft::get_instance(env)?;
    let loader = env.get_object_class(&minecraft)?.get_class_loader(env)?;
    Ok(env.define_class(
        Some(jni_str!(jni = patchit::jni, "liquidbounce/ClickGuiScreen")),
        &loader,
        &bytes,
    )?)
}
