//! A window, as large as the game's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use futures::channel::oneshot;
use gpui::{
    Bounds, Capslock, DispatchEventResult, GpuSpecs, Modifiers, Pixels, PlatformAtlas,
    PlatformDisplay, PlatformInput, PlatformInputHandler, PlatformWindow, Point, PromptButton,
    PromptLevel, RequestFrameOptions, Scene, Size, WindowAppearance, WindowBackgroundAppearance,
    WindowBounds, WindowControlArea, WindowVisibility, px, size,
};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use super::{Layer, Pictures, Shared, Surface};
use crate::scene::{Atlas, Instance, PathCurve, instances};
use crate::{Frame, PlacedPicture};

type Callback<F> = RefCell<Option<Box<F>>>;

/// What a frame consists of.
#[derive(PartialEq)]
struct Drawn {
    surface: Surface,
    instances: Vec<Instance>,
    curves: Vec<PathCurve>,
    pictures: Vec<PlacedPicture>,
}

pub(super) struct WindowState {
    layer: Layer,
    surface: Cell<Surface>,
    mouse: Cell<Point<Pixels>>,
    modifiers: Cell<Modifiers>,
    /// Whether no key is held that did something else than type.
    accepts_text: Cell<bool>,
    input_handler: RefCell<Option<PlatformInputHandler>>,
    /// The last frame, to leave out one that is the same.
    drawn: RefCell<Drawn>,
    pictures: Pictures,
    atlas: Arc<Atlas>,
    shared: Arc<Shared>,
    on_frame: Callback<dyn FnMut(RequestFrameOptions)>,
    on_input: Callback<dyn FnMut(PlatformInput) -> DispatchEventResult>,
    on_resize: Callback<dyn FnMut(Size<Pixels>, f32)>,
}

impl WindowState {
    pub(super) fn new(
        layer: Layer,
        surface: Surface,
        shared: Arc<Shared>,
        pictures: Pictures,
    ) -> Self {
        Self {
            layer,
            pictures,
            surface: Cell::new(surface),
            mouse: Cell::default(),
            modifiers: Cell::default(),
            accepts_text: Cell::new(true),
            input_handler: RefCell::default(),
            drawn: RefCell::new(Drawn {
                surface,
                instances: Vec::new(),
                curves: Vec::new(),
                pictures: Vec::new(),
            }),
            atlas: Arc::default(),
            shared,
            on_frame: RefCell::default(),
            on_input: RefCell::default(),
            on_resize: RefCell::default(),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn size(&self) -> Size<Pixels> {
        let Surface {
            width,
            height,
            scale,
        } = self.surface.get();
        size(px(width as f32 / scale), px(height as f32 / scale))
    }

    pub(super) fn input(&self, input: PlatformInput) {
        match &input {
            PlatformInput::MouseMove(event) => self.mouse.set(event.position),
            PlatformInput::ModifiersChanged(event) => self.modifiers.set(event.modifiers),
            PlatformInput::KeyUp(_) => self.accepts_text.set(true),
            _ => {}
        }
        let is_key = matches!(input, PlatformInput::KeyDown(_));
        // Taken out while it runs, as it may reach back into the window.
        let callback = self.on_input.borrow_mut().take();
        if let Some(mut callback) = callback {
            let result = callback(input);
            if is_key {
                self.accepts_text
                    .set(result.propagate && !result.default_prevented);
            }
            self.on_input.borrow_mut().get_or_insert(callback);
        }
    }

    pub(super) fn text(&self, text: &str) {
        if !self.accepts_text.get() {
            return;
        }
        let handler = self.input_handler.borrow_mut().take();
        if let Some(mut handler) = handler {
            handler.replace_text_in_range(None, text);
            self.input_handler.borrow_mut().get_or_insert(handler);
        }
    }

    pub(super) fn resize(&self, surface: Surface) {
        self.surface.set(surface);
        let callback = self.on_resize.borrow_mut().take();
        if let Some(mut callback) = callback {
            callback(self.size(), surface.scale);
            self.on_resize.borrow_mut().get_or_insert(callback);
        }
    }

    pub(super) fn frame(&self) {
        let callback = self.on_frame.borrow_mut().take();
        if let Some(mut callback) = callback {
            callback(RequestFrameOptions::default());
            self.on_frame.borrow_mut().get_or_insert(callback);
        }
        if self.layer == Layer::Menu {
            let wants_text = self.input_handler.borrow().is_some();
            self.shared.wants_text.store(wants_text, Ordering::Relaxed);
        }
    }

    /// Leaves the scene to the game, which draws it.
    fn draw(&self, scene: &Scene) {
        let surface = self.surface.get();
        let (instances, curves) = self
            .pictures
            .with_poses(|poses| instances(scene, surface.width, surface.height, poses));
        let drawn = Drawn {
            surface,
            instances,
            curves,
            pictures: self.pictures.get(),
        };
        let mut last = self.drawn.borrow_mut();
        if *last == drawn {
            return;
        }
        let (atlas_size, mut uploads) = self.atlas.take_uploads();
        let mut frame = self.shared.output(self.layer).frame.lock();
        // The game may have missed a frame, but it needs the sprites that came with it.
        if let Some(missed) = frame.take()
            && missed.atlas_size == atlas_size
        {
            uploads.splice(0..0, missed.uploads);
        }
        *frame = Some(Frame {
            width: surface.width,
            height: surface.height,
            atlas_size,
            uploads,
            instances: drawn.instances.clone(),
            curves: drawn.curves.clone(),
            pictures: drawn.pictures.clone(),
        });
        *last = drawn;
    }
}

pub(super) struct Window(pub(super) Rc<WindowState>);

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

impl PlatformWindow for Window {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.0.size())
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Fullscreen(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.size()
    }

    fn scale_factor(&self) -> f32 {
        self.0.surface.get().scale
    }

    fn is_maximized(&self) -> bool {
        true
    }

    fn is_fullscreen(&self) -> bool {
        true
    }

    fn is_active(&self) -> bool {
        true
    }

    fn is_hovered(&self) -> bool {
        true
    }

    fn visibility(&self) -> WindowVisibility {
        WindowVisibility::Visible
    }

    fn appearance(&self) -> WindowAppearance {
        WindowAppearance::Dark
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Transparent
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        None
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.0.mouse.get()
    }

    fn modifiers(&self) -> Modifiers {
        self.0.modifiers.get()
    }

    fn capslock(&self) -> Capslock {
        Capslock::default()
    }

    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        *self.0.input_handler.borrow_mut() = Some(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.0.input_handler.borrow_mut().take()
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        *self.0.on_frame.borrow_mut() = Some(callback);
    }

    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        *self.0.on_input.borrow_mut() = Some(callback);
    }

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        *self.0.on_resize.borrow_mut() = Some(callback);
    }

    fn draw(&self, scene: &Scene) {
        self.0.draw(scene);
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.atlas.clone()
    }

    /// Subpixels need to know what is below them, and that is the game.
    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }

    fn prompt(
        &self,
        _: PromptLevel,
        _: &str,
        _: Option<&str>,
        _: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        None
    }

    #[cfg(windows)]
    fn get_raw_handle(&self) -> windows::Win32::Foundation::HWND {
        windows::Win32::Foundation::HWND::default()
    }

    // The rest is up to the game, or never happens in it.
    fn resize(&mut self, _: Size<Pixels>) {}
    fn activate(&self) {}
    fn set_title(&mut self, _: &str) {}
    fn set_background_appearance(&self, _: WindowBackgroundAppearance) {}
    fn minimize(&self) {}
    fn zoom(&self) {}
    fn toggle_fullscreen(&self) {}
    fn update_ime_position(&self, _: Bounds<Pixels>) {}
    fn on_active_status_change(&self, _: Box<dyn FnMut(bool)>) {}
    fn on_visibility_change(&self, _: Box<dyn FnMut(WindowVisibility)>) {}
    fn on_hover_status_change(&self, _: Box<dyn FnMut(bool)>) {}
    fn on_moved(&self, _: Box<dyn FnMut()>) {}
    fn on_display_changed(&self, _: Box<dyn FnMut()>) {}
    fn on_should_close(&self, _: Box<dyn FnMut() -> bool>) {}
    fn on_close(&self, _: Box<dyn FnOnce()>) {}
    fn on_hit_test_window_control(&self, _: Box<dyn FnMut() -> Option<WindowControlArea>>) {}
    fn on_appearance_changed(&self, _: Box<dyn FnMut()>) {}
}
