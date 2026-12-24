//! Draws the GUI with the game's GPU device.
//!
//! A new [`Frame`] is drawn into a texture, with one call for all of it. The game shows that
//! texture until there is another one.

use gui::{BACKDROP, FRAGMENT_SHADER, Frame, Instance, VERTEX_SHADER};
use patchit::Result;
use patchit::jni::{jni_sig, jni_str};
use patchit::prelude::*;

use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::com::mojang::renderpearl::api::GpuFormat;
use crate::com::mojang::renderpearl::api::commands::RenderPass;
use crate::com::mojang::renderpearl::api::pipeline::{BlendFunction, ColorTargetState};
use crate::com::mojang::renderpearl::api::textures::{FilterMode, GpuSampler};
use crate::com::mojang::renderpearl::api::vertex::VertexFormat;
use crate::com::mojang::renderpearl::util::UncheckedAutoCloseable;
use crate::gpu::{self, Bindings, Canvas, Pipeline, Shaders, Texture, Usage};
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::renderer::RenderPipelines;

/// The corners of two triangles.
const VERTICES: i32 = 6;

pub(crate) struct Renderer {
    /// What it draws, for the names of its things on the GPU.
    name: &'static str,
    pipeline: Pipeline,
    /// Takes the pixels as they are.
    sampler: Global<GpuSampler<'static>>,
    /// Blends them, for the picture in another size.
    smooth: Global<GpuSampler<'static>>,
    /// The texture with the glyphs and icons.
    sprites: Option<Texture>,
    picture: Option<Texture>,
}

impl Renderer {
    pub(crate) fn new(env: &mut Env, name: &'static str) -> Result<Self> {
        let pipeline = pipeline(env, name)?;
        let samplers = RenderSystem::get_sampler_cache(env)?;
        let (nearest, linear) = (FilterMode::nearest(env)?, FilterMode::linear(env)?);
        let sampler = samplers.get_clamp_to_edge_filter_mode(env, &nearest)?;
        let smooth = samplers.get_clamp_to_edge_filter_mode(env, &linear)?;
        Ok(Self {
            name,
            pipeline,
            sampler: env.new_global_ref(&sampler)?,
            smooth: env.new_global_ref(&smooth)?,
            sprites: None,
            picture: None,
        })
    }

    /// Draws `frame` into the picture. An empty one leaves the picture as it was, and
    /// returns `false`.
    pub(crate) fn draw(&mut self, env: &mut Env, frame: &Frame) -> Result<bool> {
        let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
        let atlas_size = (frame.atlas_size, frame.atlas_size);
        let sprites = Texture::sized(
            &mut self.sprites,
            env,
            &format!("{} sprites", self.name),
            atlas_size,
            false,
        )?;
        for upload in &frame.uploads {
            let area = upload.area;
            let (start, size) = ((area.left, area.top), (area.width(), area.height()));
            // Text brings hundreds of them.
            env.with_local_frame(8, |env| {
                sprites.write(env, &encoder, start, size, &upload.pixels)
            })?;
        }

        if frame.width == 0 || frame.height == 0 || frame.instances.is_empty() {
            // The window is minimized, or the GUI is closed.
            return Ok(false);
        }
        let picture = (frame.width, frame.height);
        let picture = Texture::sized(&mut self.picture, env, self.name, picture, false)?;
        let instances = gpu::upload(env, &frame.instances, Usage::Vertices)?;
        let count = i32::try_from(frame.instances.len()).unwrap_or(i32::MAX);
        // A buffer cannot be empty, and the shader has to have one.
        let curves = match frame.curves.as_flattened() {
            [] => &[[0.0; 4]],
            curves => curves,
        };
        let curves = gpu::vectors(env, curves)?;
        let canvas = Canvas {
            color: &picture.color(env)?,
            // So that the game shows through.
            clear: true,
            depth: None,
        };
        let sprites = sprites.color(env)?;
        gpu::render_pass(env, canvas, |env, pass: &RenderPass| {
            pass.set_pipeline(env, &self.pipeline)?;
            gpu::bind_texture(env, pass, "Sprites", &sprites, &self.sampler)?;
            gpu::bind_buffer(env, pass, "Curves", &curves)?;
            pass.set_vertex_buffer(env, 0, &instances)?;
            Ok(pass.draw(env, VERTICES, count, 0, 0)?)
        })?;
        AsRef::<UncheckedAutoCloseable>::as_ref(&curves).close(env)?;
        Ok(true)
    }

    /// Dims what the game has drawn so far, as much as [`BACKDROP`] does at an `opacity` of 1.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )]
    pub(super) fn dim(env: &mut Env, graphics: &GuiGraphicsExtractor, opacity: f32) -> Result<()> {
        let (width, height) = (graphics.gui_width(env)?, graphics.gui_height(env)?);
        let alpha = ((BACKDROP >> 24) as f32 * opacity).round() as u32;
        let backdrop = (alpha << 24) | (BACKDROP & 0x00FF_FFFF);
        graphics.fill_int_int_int_int_int(env, 0, 0, width, height, backdrop.cast_signed())?;
        Ok(())
    }

    /// Lays the picture over what the game has drawn so far.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )]
    pub(crate) fn show(
        &self,
        env: &mut Env,
        graphics: &GuiGraphicsExtractor,
        scale: f32,
        opacity: f32,
    ) -> Result<()> {
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        let (width, height) = (graphics.gui_width(env)?, graphics.gui_height(env)?);
        let view = picture.color(env)?;
        let pipeline = RenderPipelines::gui_textured_premultiplied_alpha(env)?;
        // The colors are multiplied by the alpha, so all channels fade.
        let tint = u32::from_ne_bytes([(255.0 * opacity).round() as u8; 4]).cast_signed();
        let is_scaled = (scale - 1.0).abs() > f32::EPSILON;
        let sampler = if is_scaled {
            &self.smooth
        } else {
            &self.sampler
        };
        let transform = graphics.pose(env)?;
        if is_scaled {
            let middle = (width as f32 / 2.0, height as f32 / 2.0);
            env.call_method(
                &transform,
                jni_str!(jni = patchit::jni, "pushMatrix"),
                jni_sig!(jni = patchit::jni, "()Lorg/joml/Matrix3x2fStack;"),
                &[],
            )?;
            env.call_method(
                &transform,
                jni_str!(jni = patchit::jni, "scaleAround"),
                jni_sig!(jni = patchit::jni, "(FFF)Lorg/joml/Matrix3x2f;"),
                &[scale.into(), middle.0.into(), middle.1.into()],
            )?;
        }
        graphics
            .inner_blit_render_pipeline_gpu_texture_view_gpu_sampler_int_int_int_int_float_float_float_float_int(
                env, &pipeline, &view, sampler, 0, 0, width, height, 0.0, 1.0, 0.0, 1.0, tint,
            )?;
        if is_scaled {
            env.call_method(
                &transform,
                jni_str!(jni = patchit::jni, "popMatrix"),
                jni_sig!(jni = patchit::jni, "()Lorg/joml/Matrix3x2fStack;"),
                &[],
            )?;
        }
        Ok(())
    }
}

/// How to draw [`Instance`]s.
fn pipeline(env: &mut Env, name: &str) -> Result<Pipeline> {
    let shaders = Shaders {
        vertex: VERTEX_SHADER,
        fragment: FRAGMENT_SHADER,
    };
    let bindings = Bindings {
        samplers: &["Sprites"],
        uniforms: &[],
        buffers: &["Curves"],
    };
    gpu::pipeline(
        env,
        &name.to_lowercase(),
        shaders,
        bindings,
        |env, builder| {
            // Once for each instance, not for each vertex.
            let mut format = VertexFormat::builder(env, 1)?;
            let four_floats = GpuFormat::rgba32_float(env)?;
            for name in Instance::ATTRIBUTES {
                let name = env.new_string(name)?;
                format = format.add_attribute_string_gpu_format(env, &name, &four_floats)?;
            }
            let format = format.build(env)?;
            let blend = BlendFunction::translucent_premultiplied_alpha(env)?;
            let blend = ColorTargetState::new_blend_function(env, &blend)?;
            Ok(builder
                .with_vertex_binding(env, 0, &format)?
                .with_color_target_state_color_target_state(env, &blend)?)
        },
    )
}
