//! Draws the entities that [`Chams`] shows a second time, without the world in front of them.
//!
//! The game first collects what to draw, and then draws all of it. While it does the first,
//! the models of these entities go to a storage of our own instead. They are drawn from it
//! into a texture with its own depth, and that is laid over the world, see [`renderer`].
//!
//! All of this runs on the game's thread.

mod renderer;

use std::cell::{Cell, RefCell};

use client::Client;
use client::modules::client::Targets;
use client::modules::render::Chams;
use client::target::EntityStatus;
use patchit::prelude::*;
use patchit::{Error, Result};

use crate::com::mojang::blaze3d::vertex::PoseStack;
use crate::java::JavaMap;
use crate::mixins::client::renderer::entity::state::{is_chams_target, set_chams_target};
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::model::Model;
use crate::net::minecraft::client::renderer::SubmitNodeStorage;
use crate::net::minecraft::client::renderer::entity::state::EntityRenderState;
use crate::net::minecraft::client::renderer::item::ItemStackRenderState_FoilType;
use crate::net::minecraft::client::renderer::rendertype::RenderType;
use crate::net::minecraft::client::renderer::texture::UvMapping;
use crate::net::minecraft::client::resources::model::geometry::ItemQuads;
use crate::net::minecraft::world::entity::Entity;
use crate::net::minecraft::world::item::ItemDisplayContext;
use crate::player::local_player;
use crate::target::entity_status;
use renderer::Renderer;

thread_local! {
    static CAPTURE: Capture = const { Capture::new() };
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

/// What the game collects right now.
struct Capture {
    /// Only while the game collects what is in the world. Anything else, like the item in
    /// the own hand, is drawn as always.
    active: Cell<bool>,
    /// A model of an entity to show.
    model: Cell<bool>,
    /// An item in the hands of an entity to show.
    held_item: Cell<bool>,
    /// The storage of our own collects something, with the same methods as the game's.
    storing: Cell<bool>,
    /// The item that the game collects is in our storage.
    item_stored: Cell<bool>,
    /// Made with the first model of a frame.
    storage: RefCell<Option<Global<SubmitNodeStorage<'static>>>>,
}

impl Capture {
    const fn new() -> Self {
        Self {
            active: Cell::new(false),
            model: Cell::new(false),
            held_item: Cell::new(false),
            storing: Cell::new(false),
            item_stored: Cell::new(false),
            storage: RefCell::new(None),
        }
    }

    fn stop(&self) {
        self.active.set(false);
        self.model.set(false);
        self.held_item.set(false);
    }

    fn is_wanted(&self) -> bool {
        self.active.get() && !self.storing.get() && (self.model.get() || self.held_item.get())
    }

    /// Calls `store` with our storage.
    fn store<'local>(
        &self,
        env: &mut Env<'local>,
        store: impl FnOnce(&mut Env<'local>, &SubmitNodeStorage) -> Result<()>,
    ) -> Result<()> {
        if self.storage.borrow().is_none() {
            let storage = SubmitNodeStorage::new(env)?;
            let improved = Minecraft::get_instance(env)?
                .game_renderer(env)?
                .use_improved_transparency(env)?;
            storage.set_use_improved_transparency(env, improved)?;
            *self.storage.borrow_mut() = Some(env.new_global_ref(&storage)?);
        }
        let storage = self.storage.borrow();
        let storage = storage.as_ref().ok_or_else(|| Error::msg("no storage"))?;
        self.storing.set(true);
        let stored = store(env, storage);
        self.storing.set(false);
        stored
    }
}

/// Remembers in `state` whether to show `entity`.
pub fn track_entity<'local>(
    env: &mut Env<'local>,
    entity: &Entity<'local>,
    state: &EntityRenderState,
) -> Result<()> {
    if !is_running() {
        return Ok(());
    }
    let Some(player) = local_player(env)? else {
        return Ok(());
    };
    let status = entity_status(env, entity, &player)?;
    if shows(&status) {
        set_chams_target(env, state)?;
    }
    Ok(())
}

fn is_running() -> bool {
    Client::get().modules().is_running_and(|_: &Chams| true)
}

fn shows(entity: &EntityStatus) -> bool {
    let modules = Client::get().modules();
    let mut custom = None;
    modules.is_running_and(|chams: &Chams| {
        let targets = &chams.custom_targets;
        custom = targets.enabled.then(|| targets.contains(entity));
        true
    });
    custom.unwrap_or_else(|| {
        modules.is_running_and(|targets: &Targets| targets.visual.contains(entity))
    })
}

/// The game is about to draw a model with this type, for the entity of `state`.
pub fn track_model(
    env: &mut Env,
    state: &EntityRenderState,
    render_type: &RenderType,
) -> Result<()> {
    if !CAPTURE.with(|capture| capture.active.get()) {
        return Ok(());
    }
    let is_target = is_chams_target(env, state)? && is_supported(env, render_type)?;
    CAPTURE.with(|capture| capture.model.set(is_target));
    Ok(())
}

/// The game is about to draw the item in a hand of the entity of `state`.
pub fn track_held_item(env: &mut Env, state: &EntityRenderState) -> Result<()> {
    if CAPTURE.with(|capture| capture.active.get()) {
        let is_target = is_chams_target(env, state)?;
        CAPTURE.with(|capture| capture.held_item.set(is_target));
    }
    Ok(())
}

pub fn end_held_item() {
    CAPTURE.with(|capture| capture.held_item.set(false));
}

/// What comes next belongs to something else.
pub fn end_entity() {
    CAPTURE.with(|capture| capture.model.set(false));
}

/// Whether it is drawn with a texture, and not as an outline.
fn is_supported(env: &mut Env, render_type: &RenderType) -> Result<bool> {
    if render_type.is_null() || render_type.is_outline(env)? {
        return Ok(false);
    }
    let textures = render_type.state(env)?.textures(env)?;
    let textures = env.cast_local::<JavaMap>(textures)?;
    let name = env.new_string("Sampler0")?;
    Ok(textures.contains_key(env, &name)?)
}

/// What the game was told to draw.
pub struct ModelCall<'a, 'local> {
    pub model: &'a Model<'local>,
    pub state: &'a JObject<'local>,
    pub pose: &'a PoseStack<'local>,
    pub render_type: &'a RenderType<'local>,
    pub light: i32,
    pub overlay: i32,
    pub tint: i32,
    pub uv_mapping: &'a UvMapping<'local>,
}

/// Takes the model, if it is one to show. Returns whether it did: then the game must not
/// draw it.
pub fn capture_model(env: &mut Env, call: &ModelCall) -> Result<bool> {
    CAPTURE.with(|capture| {
        if !capture.is_wanted() || !is_supported(env, call.render_type)? {
            return Ok(false);
        }
        capture.store(env, |env, storage| {
            Ok(storage.submit_model(
                env,
                call.model,
                call.state,
                call.pose,
                call.render_type,
                call.light,
                call.overlay,
                call.tint,
                call.uv_mapping,
                0,
            )?)
        })?;
        Ok(true)
    })
}

/// What the game was told to draw.
pub struct ItemCall<'a, 'local> {
    pub pose: &'a PoseStack<'local>,
    pub context: &'a ItemDisplayContext<'local>,
    pub light: i32,
    pub overlay: i32,
    pub tints: &'a JIntArray<'local>,
    pub quads: &'a ItemQuads<'local>,
    pub foil: &'a ItemStackRenderState_FoilType<'local>,
}

/// Takes the item, if it is one to show, see [`is_item_captured`].
pub fn capture_item(env: &mut Env, call: &ItemCall) -> Result<()> {
    CAPTURE.with(|capture| {
        let is_wanted = capture.is_wanted();
        if is_wanted {
            capture.store(env, |env, storage| {
                Ok(storage.submit_item(
                    env,
                    call.pose,
                    call.context,
                    call.light,
                    call.overlay,
                    0,
                    call.tints,
                    call.quads,
                    call.foil,
                )?)
            })?;
        }
        capture.item_stored.set(is_wanted);
        Ok(())
    })
}

/// Whether the game must not draw the item that it collects.
pub fn is_item_captured() -> bool {
    CAPTURE.with(|capture| capture.item_stored.get())
}

/// The game starts to collect what is in the world.
pub fn begin_frame(env: &mut Env) {
    CAPTURE.with(|capture| {
        capture.stop();
        *capture.storage.borrow_mut() = None;
        capture.active.set(is_running());
        if !capture.active.get()
            && let Some(renderer) = RENDERER.take()
        {
            attempt(env, |env| renderer.free(env));
        }
    });
}

/// The game has collected what is in the world.
pub fn end_capture() {
    CAPTURE.with(Capture::stop);
}

/// Draws the entities into a texture. The game is about to draw the world, and has set
/// everything up for that.
pub fn draw(env: &mut Env) {
    let Some(storage) = CAPTURE.with(|capture| capture.storage.take()) else {
        return;
    };
    attempt(env, |env| {
        RENDERER.with_borrow_mut(|renderer| {
            let renderer = match renderer {
                Some(renderer) => renderer,
                None => renderer.insert(Renderer::new(env)?),
            };
            renderer.draw(env, &storage)
        })
    });
}

/// Lays the entities over the world, which is complete now.
pub fn show(env: &mut Env) {
    attempt(env, |env| {
        RENDERER.with_borrow_mut(|renderer| match renderer {
            Some(renderer) => renderer.show(env),
            None => Ok(()),
        })
    });
}

/// Turns the module off if `action` fails, as it would fail again in each frame.
fn attempt(env: &mut Env, action: impl FnOnce(&mut Env) -> Result<()>) {
    let Err(error) = action(env) else {
        return;
    };
    eprintln!("[liquidbounce] Chams: {error}");
    if env.exception_check() {
        env.exception_describe();
        env.exception_clear();
    }
    if let Some(module) = Client::get().modules().get::<Chams>() {
        module.disable();
    }
}
