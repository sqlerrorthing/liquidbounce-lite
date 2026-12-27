//! Draws the [shapes](client::render) that modules add to the world and to the HUD.
//!
//! The game first collects everything that it shows in a frame, and then draws it. The HUD
//! is collected in the first part, and the world is drawn in the second one, so the camera
//! is kept in between.
//!
//! All of this runs on the game's thread.

mod renderer;

use std::cell::{Cell, RefCell};

use bindings::FromJava;
use client::event::{OverlayRenderEvent, WorldRenderEvent};
use client::modules::render::DoRender;
use client::render::{Camera, OverlayShape};
use client::{Client, DVec3, Mat4, Vec2, Vec3};
use configuration::Color;
use patchit::Result;
use patchit::prelude::*;

use crate::anti_blind::hides;
use crate::com::mojang::blaze3d::vertex::{PoseStack, PoseStack_Pose};
use crate::java::{Matrix3x2fStack, matrix};
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::renderer::GameRenderer;
use crate::net::minecraft::client::{DeltaTracker, Minecraft};
use renderer::{Batches, Renderer};

thread_local! {
    /// The camera of this frame, and how much of the tick is over.
    static VIEW: Cell<Option<(Camera, f32)>> = const { Cell::new(None) };
    /// What to draw over the world of this frame.
    static OVERLAY: RefCell<Batches> = const { RefCell::new(Batches::new()) };
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
    /// Whether drawing has failed. It would again in each frame.
    static IS_BROKEN: Cell<bool> = const { Cell::new(false) };
}

/// Remembers the camera. The game has collected what is in the world.
pub fn set_camera(env: &mut Env, game: &GameRenderer, delta: &DeltaTracker) -> Result<()> {
    let partial_ticks = delta.get_game_time_delta_partial_tick(env, false)?;
    let camera = env.with_local_frame(32, |env| camera(env, game))?;
    VIEW.set(Some((camera, partial_ticks)));
    Ok(())
}

/// The camera as `GameRenderer.renderLevel` will set it up.
fn camera(env: &mut Env, game: &GameRenderer) -> Result<Camera> {
    let state = game.game_render_state(env)?;
    let (level, options) = (
        state.level_render_state(env)?,
        state.options_render_state(env)?,
    );
    let camera = level.camera_render_state(env)?;

    let bobbing = PoseStack::new(env)?;
    game.bob_hurt(env, &camera, &bobbing)?;
    if options.bob_view(env)? {
        game.bob_view(env, &camera, &bobbing)?;
    }
    let bobbing = bobbing.last(env)?;
    let bobbing = env.cast_local::<PoseStack_Pose>(bobbing)?.pose(env)?;

    let player = level.player_render_state(env)?;
    let nausea = if hides(DoRender::Nausea) {
        0.0
    } else {
        let portal = player.portal_effect_intensity(env)?;
        portal.max(player.nausea_effect_intensity(env)?)
    };
    let angle = player.spinning_effect_angle(env)?;
    let distortion = distortion(nausea * options.screen_effect_scale(env)?.powi(2), angle);

    let projection = camera.projection_matrix(env)?;
    let view = camera.view_rotation_matrix(env)?;
    let position = camera.pos(env)?;
    Ok(Camera {
        position: DVec3::from_java(env, &position)?,
        view: matrix(env, view)?,
        projection: matrix(env, projection)? * matrix(env, bobbing)? * distortion,
    })
}

/// How the game distorts the world while the player gets sick.
fn distortion(strength: f32, angle: f32) -> Mat4 {
    if strength <= 0.0 {
        return Mat4::IDENTITY;
    }
    let stretch = 1.0 / (5.0 / (strength * strength + 5.0) - strength * 0.04).powi(2);
    let turn = Mat4::from_axis_angle(Vec3::new(0.0, 1.0, 1.0).normalize(), angle.to_radians());
    turn * Mat4::from_scale(Vec3::new(stretch, 1.0, 1.0)) * turn.transpose()
}

/// Lets modules draw below the HUD, which the game is about to collect.
pub fn collect_overlay(env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
    let Some((camera, partial_ticks)) = VIEW.get() else {
        return Ok(());
    };
    #[allow(clippy::cast_precision_loss)]
    let size = Vec2::new(
        graphics.gui_width(env)? as f32,
        graphics.gui_height(env)? as f32,
    );
    let event = Client::get().bus().post(OverlayRenderEvent {
        camera,
        partial_ticks,
        size,
        shapes: Vec::new(),
    });
    let mut overlay = Batches::new();
    for shape in event.shapes {
        match shape {
            OverlayShape::Text {
                text,
                center,
                size,
                shadow,
                color,
            } => draw_text(env, graphics, &text, center, size, shadow, color)?,
            OverlayShape::Triangle {
                corners,
                color,
                outline_color,
            } => overlay.add_triangle(corners.map(|corner| corner / size), color, outline_color),
        }
    }
    OVERLAY.set(overlay);
    Ok(())
}

/// Draws a line of text with the font of the game.
fn draw_text(
    env: &mut Env,
    graphics: &GuiGraphicsExtractor,
    text: &str,
    center: Vec2,
    size: f32,
    shadow: bool,
    color: Color,
) -> Result<()> {
    /// The size of the font as the game draws it.
    const FONT_SIZE: f32 = 8.0;

    let font = Minecraft::get_instance(env)?.font(env)?;
    let text = env.new_string(text)?;
    #[allow(clippy::cast_precision_loss)]
    let area = Vec2::new(font.width_string(env, &text)? as f32, FONT_SIZE);
    let scale = size / FONT_SIZE;
    let start = center - area * scale / 2.0;

    let pose = graphics.pose(env)?;
    let pose = env.cast_local::<Matrix3x2fStack>(pose)?;
    pose.push_matrix(env)?;
    pose.translate(env, start.x, start.y)?;
    pose.scale(env, scale, scale)?;
    let color = color.to_argb_u32().cast_signed();
    let drawn = graphics.text_font_string_int_int_int_bool(env, &font, &text, 0, 0, color, shadow);
    pose.pop_matrix(env)?;
    Ok(drawn?)
}

/// Lets modules draw into the world, which the game has just drawn.
pub fn draw_world(env: &mut Env) {
    let Some((camera, partial_ticks)) = VIEW.get() else {
        return;
    };
    let event = Client::get().bus().post(WorldRenderEvent {
        camera,
        partial_ticks,
        drawings: Vec::new(),
    });
    let mut batches = Batches::new();
    for drawing in event.drawings {
        batches.add(drawing, camera.position);
    }
    draw(env, &batches, camera.view, camera.projection);
}

/// Draws what lies over the world but below the HUD. The game has drawn everything else.
pub fn draw_overlay(env: &mut Env) {
    let overlay = OVERLAY.replace(Batches::new());
    // From the upper left corner of the screen, which is 1 high and wide.
    let screen = Mat4::from_translation(Vec3::new(-1.0, 1.0, 0.0))
        * Mat4::from_scale(Vec3::new(2.0, -2.0, 1.0));
    draw(env, &overlay, Mat4::IDENTITY, screen);
    VIEW.set(None);
}

fn draw(env: &mut Env, batches: &Batches, view: Mat4, projection: Mat4) {
    if batches.is_empty() || IS_BROKEN.get() {
        return;
    }
    let drawn = RENDERER.with_borrow_mut(|renderer| {
        let renderer = match renderer {
            Some(renderer) => renderer,
            None => renderer.insert(Renderer::new(env)?),
        };
        env.with_local_frame(64, |env| renderer.draw(env, batches, view, projection))
    });
    if let Err(error) = drawn {
        eprintln!("[liquidbounce] cannot draw in the world: {error}");
        if env.exception_check() {
            env.exception_describe();
            env.exception_clear();
        }
        IS_BROKEN.set(true);
    }
}
