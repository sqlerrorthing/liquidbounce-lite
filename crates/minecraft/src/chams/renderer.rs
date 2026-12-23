//! The drawing itself.
//!
//! The entities are in a texture of the size of the screen. Where one is behind the world,
//! `Image` shows a picture instead, and `Shader` makes a silhouette, from which a style draws
//! its effect: two passes measure how far each pixel is from the silhouettes (see
//! `shaders/effect.glsl`), and a third one draws with that.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;

use client::Client;
use client::modules::render::Chams;
use client::modules::render::chams::{ChamsMode, Effect, Filtering, Style};
use configuration::Color;
use patchit::Result;
use patchit::prelude::*;

use crate::com::mojang::blaze3d::pipeline::RenderTarget;
use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::com::mojang::renderpearl::api::commands::RenderPass;
use crate::com::mojang::renderpearl::api::pipeline::{BlendFunction, ColorTargetState};
use crate::com::mojang::renderpearl::api::textures::{FilterMode, GpuSampler, GpuTextureView};
use crate::gpu::{self, Bindings, Canvas, Pipeline, Shaders, Texture, Usage};
use crate::java::Vector3fc;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::renderer::feature::{
    FeatureRenderDispatcher, FeatureRenderDispatcher_PreparedFrame,
};
use crate::net::minecraft::client::renderer::{RenderBuffers, SubmitNodeStorage};

/// What a pass reads, with the texture of the entities.
const ENTITY_SAMPLERS: &[&str] = &["entityColor", "entityDepth", "sceneDepth"];
/// Of the triangle that covers the screen.
const VERTICES: i32 = 3;

macro_rules! shader {
    ($name:literal) => {
        include_str!(concat!("shaders/", $name))
    };
}

/// A shader of ours that covers the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Fragment {
    Normal,
    Image,
    Visible,
    Hidden,
    FieldRows,
    FieldColumns,
    Smooth,
    Outline,
    Neon,
    Rainbow,
    Ripple,
    Hologram,
    Halftone,
    Chromatic,
    Aura,
}

impl Fragment {
    fn of(style: &Style) -> Self {
        match style {
            Style::Smooth(_) => Self::Smooth,
            Style::Outline(_) => Self::Outline,
            Style::Neon(_) => Self::Neon,
            Style::Rainbow(_) => Self::Rainbow,
            Style::Ripple(_) => Self::Ripple,
            Style::Hologram(_) => Self::Hologram,
            Style::Halftone(_) => Self::Halftone,
            Style::Chromatic(_) => Self::Chromatic,
            Style::Aura(_) => Self::Aura,
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::Normal => shader!("normal.frag"),
            Self::Image => shader!("image.frag"),
            Self::Visible => shader!("visible.frag"),
            Self::Hidden => shader!("hidden.frag"),
            Self::FieldRows => shader!("field_rows.frag"),
            Self::FieldColumns => shader!("field_columns.frag"),
            Self::Smooth => shader!("styles/smooth.frag"),
            Self::Outline => shader!("styles/outline.frag"),
            Self::Neon => shader!("styles/neon.frag"),
            Self::Rainbow => shader!("styles/rainbow.frag"),
            Self::Ripple => shader!("styles/ripple.frag"),
            Self::Hologram => shader!("styles/hologram.frag"),
            Self::Halftone => shader!("styles/halftone.frag"),
            Self::Chromatic => shader!("styles/chromatic.frag"),
            Self::Aura => shader!("styles/aura.frag"),
        }
    }

    fn bindings(self) -> Bindings<'static> {
        let (samplers, uniforms): (&[&str], &[&str]) = match self {
            Self::Normal => (&["entityColor"], &[]),
            Self::Image => (
                &["entityColor", "entityDepth", "sceneDepth", "image"],
                &["ChamsData"],
            ),
            Self::Visible => (ENTITY_SAMPLERS, &[]),
            Self::Hidden => (ENTITY_SAMPLERS, &["Silhouette"]),
            Self::Aura => (&["InSampler"], &["Globals", "EffectData", "EffectView"]),
            _ => (&["InSampler"], &["Globals", "EffectData"]),
        };
        Bindings { samplers, uniforms }
    }

    /// Whether it goes over what is there, instead of replacing it.
    fn blends(self) -> bool {
        matches!(
            self,
            Self::Normal | Self::Image | Self::Visible | Self::Hidden
        )
    }

    fn compile(self, env: &mut Env) -> Result<Pipeline> {
        let source = self
            .source()
            .replace("#include \"effect.glsl\"", shader!("effect.glsl"));
        let shaders = Shaders {
            vertex: shader!("screenquad.vert"),
            fragment: &source,
        };
        let name = format!("chams/{self:?}").to_lowercase();
        gpu::pipeline(env, &name, shaders, self.bindings(), |env, builder| {
            let state = if self.blends() {
                let blend = BlendFunction::translucent(env)?;
                ColorTargetState::new_blend_function(env, &blend)?
            } else {
                ColorTargetState::default(env)?
            };
            Ok(builder.with_color_target_state_color_target_state(env, &state)?)
        })
    }
}

#[derive(Default)]
struct Pipelines(HashMap<Fragment, Pipeline>);

impl Pipelines {
    fn get(&mut self, env: &mut Env, fragment: Fragment) -> Result<&Pipeline> {
        Ok(match self.0.entry(fragment) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(fragment.compile(env)?),
        })
    }
}

/// The settings of the mode, for one frame.
enum Look {
    Normal,
    Image {
        placement: [f32; 4],
        repeats: bool,
        filtering: Filtering,
    },
    Shader {
        color: Color,
        style: Fragment,
        effect: Effect,
    },
}

/// The file of the mode `Image`.
struct Picture {
    file: String,
    /// `None` if it cannot be read.
    texture: Option<Texture>,
}

pub(super) struct Renderer {
    buffers: Global<RenderBuffers<'static>>,
    dispatcher: Global<FeatureRenderDispatcher<'static>>,
    /// What the dispatcher has drawn, until the frame is over.
    frame: Option<Global<FeatureRenderDispatcher_PreparedFrame<'static>>>,
    /// Takes the pixels as they are.
    sampler: Global<GpuSampler<'static>>,
    pipelines: Pipelines,
    entities: Option<Texture>,
    silhouettes: Option<Texture>,
    rows: Option<Texture>,
    field: Option<Texture>,
    picture: Option<Picture>,
}

impl Renderer {
    pub(super) fn new(env: &mut Env) -> Result<Self> {
        let minecraft = Minecraft::get_instance(env)?;
        let models = minecraft.get_model_manager(env)?;
        let atlases = minecraft.get_atlas_manager(env)?;
        let font = minecraft.font(env)?;
        let state = minecraft.game_renderer(env)?.game_render_state(env)?;
        // One builder for chunks, which are never drawn with it.
        let buffers = RenderBuffers::new(env, 1)?;
        let dispatcher =
            FeatureRenderDispatcher::new(env, &buffers, &models, &atlases, &font, &state)?;
        let nearest = FilterMode::nearest(env)?;
        let sampler =
            RenderSystem::get_sampler_cache(env)?.get_clamp_to_edge_filter_mode(env, &nearest)?;
        Ok(Self {
            buffers: env.new_global_ref(&buffers)?,
            dispatcher: env.new_global_ref(&dispatcher)?,
            frame: None,
            sampler: env.new_global_ref(&sampler)?,
            pipelines: Pipelines::default(),
            entities: None,
            silhouettes: None,
            rows: None,
            field: None,
            picture: None,
        })
    }

    pub(super) fn free(mut self, env: &mut Env) -> Result<()> {
        self.end_frame(env)?;
        let picture = self.picture.and_then(|picture| picture.texture);
        let textures = [
            self.entities,
            self.silhouettes,
            self.rows,
            self.field,
            picture,
        ];
        for texture in textures.into_iter().flatten() {
            texture.free(env)?;
        }
        self.dispatcher.close(env)?;
        Ok(self.buffers.close(env)?)
    }

    fn end_frame(&mut self, env: &mut Env) -> Result<()> {
        if let Some(frame) = self.frame.take() {
            frame.close(env)?;
            self.buffers.end_frame(env)?;
        }
        Ok(())
    }

    /// Draws the entities of `storage`.
    pub(super) fn draw(&mut self, env: &mut Env, storage: &SubmitNodeStorage) -> Result<()> {
        // An error may have kept the last one from being shown.
        self.end_frame(env)?;
        let scene = scene(env)?;
        let size = size(env, &scene)?;
        let entities = Texture::sized(&mut self.entities, env, "Chams", size, true)?;
        let frame = self.dispatcher.prepare_frame(env, storage)?;
        let frame = &*self.frame.insert(env.new_global_ref(&frame)?);
        let canvas = Canvas {
            color: &entities.color(env)?,
            clear: true,
            depth: Some(&entities.depth(env)?),
        };
        gpu::render_pass(env, canvas, |env, pass| {
            RenderSystem::bind_default_uniforms(env, pass)?;
            Ok(FeatureRenderDispatcher::render_all_features(
                env, pass, frame,
            )?)
        })
    }

    /// Lays the entities over the scene, if there are any.
    pub(super) fn show(&mut self, env: &mut Env) -> Result<()> {
        if self.frame.is_none() {
            return Ok(());
        }
        let shown = self.lay_over(env);
        if shown.is_ok() {
            self.end_frame(env)?;
        }
        shown
    }

    fn lay_over(&mut self, env: &mut Env) -> Result<()> {
        let scene = scene(env)?;
        let screen = size(env, &scene)?;
        let look = self.look(env, screen)?;
        let Some(entities) = &self.entities else {
            return Ok(());
        };
        let scene_color = scene.get_color_texture_view(env)?;
        let scene_depth = scene.get_depth_texture_view(env)?;
        let color = entities.color(env)?;
        let depth = entities.depth(env)?;
        let sampler = &self.sampler;
        let bind_entities = |env: &mut Env, pass: &RenderPass| {
            let textures = [&color, &depth, &scene_depth];
            for (name, texture) in ENTITY_SAMPLERS.iter().zip(textures) {
                gpu::bind_texture(env, pass, name, texture, sampler)?;
            }
            Ok(())
        };
        let on_scene = Canvas {
            color: &scene_color,
            clear: false,
            depth: None,
        };

        match look {
            Look::Normal => {
                let pipeline = self.pipelines.get(env, Fragment::Normal)?;
                fill(env, on_scene, pipeline, |env, pass| {
                    gpu::bind_texture(env, pass, "entityColor", &color, sampler)
                })
            }
            Look::Image {
                placement,
                repeats,
                filtering,
            } => {
                let picture = self.picture.as_ref();
                let Some(picture) = picture.and_then(|picture| picture.texture.as_ref()) else {
                    return Ok(());
                };
                let picture = picture.color(env)?;
                let picture_sampler = picture_sampler(env, repeats, filtering)?;
                let placement = gpu::upload(env, &placement, Usage::Uniform)?;
                let pipeline = self.pipelines.get(env, Fragment::Image)?;
                fill(env, on_scene, pipeline, |env, pass| {
                    bind_entities(env, pass)?;
                    gpu::bind_texture(env, pass, "image", &picture, &picture_sampler)?;
                    gpu::bind_uniform(env, pass, "ChamsData", &placement)
                })
            }
            Look::Shader {
                color: silhouette_color,
                style,
                effect,
            } => {
                let pipeline = self.pipelines.get(env, Fragment::Visible)?;
                fill(env, on_scene, pipeline, bind_entities)?;

                let size = entities.size();
                let silhouettes =
                    Texture::sized(&mut self.silhouettes, env, "Chams silhouettes", size, false)?;
                let silhouette_view = silhouettes.color(env)?;
                let canvas = Canvas {
                    color: &silhouette_view,
                    clear: true,
                    depth: None,
                };
                let silhouette_color = gpu::upload(env, &floats(silhouette_color), Usage::Uniform)?;
                let pipeline = self.pipelines.get(env, Fragment::Hidden)?;
                fill(env, canvas, pipeline, |env, pass| {
                    bind_entities(env, pass)?;
                    gpu::bind_uniform(env, pass, "Silhouette", &silhouette_color)
                })?;

                let rows = Texture::sized(&mut self.rows, env, "Chams rows", size, false)?;
                let field = Texture::sized(&mut self.field, env, "Chams field", size, false)?;
                let (rows, field) = (rows.color(env)?, field.color(env)?);
                let data = gpu::upload(env, &effect_data(&effect), Usage::Uniform)?;
                let view = effect_view(env, size)?;
                let view = gpu::upload(env, &view, Usage::Uniform)?;
                // The style replaces the silhouettes.
                let passes: [(Fragment, &GpuTextureView, &GpuTextureView); 3] = [
                    (Fragment::FieldRows, &silhouette_view, &rows),
                    (Fragment::FieldColumns, &rows, &field),
                    (style, &field, &silhouette_view),
                ];
                for (fragment, input, output) in passes {
                    let canvas = Canvas {
                        color: output,
                        clear: false,
                        depth: None,
                    };
                    let pipeline = self.pipelines.get(env, fragment)?;
                    fill(env, canvas, pipeline, |env, pass| {
                        RenderSystem::bind_default_uniforms(env, pass)?;
                        gpu::bind_texture(env, pass, "InSampler", input, sampler)?;
                        gpu::bind_uniform(env, pass, "EffectData", &data)?;
                        if fragment == Fragment::Aura {
                            gpu::bind_uniform(env, pass, "EffectView", &view)?;
                        }
                        Ok(())
                    })?;
                }
                // Blends like the game's own outlines of entities.
                silhouettes
                    .target()
                    .blit_and_blend_to_texture(env, &scene_color, &scene_depth)?;
                Ok(())
            }
        }
    }

    /// The module's settings. `Normal` if there is no picture for the mode `Image`.
    fn look(&mut self, env: &mut Env, screen: (u32, u32)) -> Result<Look> {
        let Some(module) = Client::get().modules().get::<Chams>() else {
            return Ok(Look::Normal);
        };
        let file = module.with(|chams| match chams.mode.get() {
            ChamsMode::Image(image) => Some(image.file.clone()),
            _ => None,
        });
        let mut picture_size = None;
        if let Some(Some(file)) = file {
            self.load_picture(env, file)?;
            let picture = self.picture.as_ref();
            picture_size = picture
                .and_then(|picture| picture.texture.as_ref())
                .map(Texture::size);
        }
        let look = module.with(|chams| match (chams.mode.get(), picture_size) {
            (ChamsMode::Image(image), Some(size)) => Look::Image {
                placement: image.placement(screen, size),
                repeats: image.repeats(),
                filtering: image.filtering,
            },
            (ChamsMode::Shader(shader), _) => {
                let style = shader.style.get();
                Look::Shader {
                    color: shader.color,
                    style: Fragment::of(style),
                    effect: style.effect(),
                }
            }
            _ => Look::Normal,
        });
        Ok(look.unwrap_or(Look::Normal))
    }

    /// Reads the file, unless that is done.
    fn load_picture(&mut self, env: &mut Env, file: String) -> Result<()> {
        if let Some(old) = self.picture.take_if(|picture| picture.file != file)
            && let Some(texture) = old.texture
        {
            texture.free(env)?;
        }
        if self.picture.is_some() {
            return Ok(());
        }
        let pixels = if file.is_empty() {
            None
        } else {
            match image::open(Path::new(&file)) {
                Ok(picture) => Some(picture.into_rgba8()),
                Err(error) => {
                    eprintln!("[liquidbounce] Chams: cannot read the picture {file}: {error}");
                    None
                }
            }
        };
        let texture = match pixels {
            Some(pixels) => {
                let size = pixels.dimensions();
                let texture = Texture::new(env, "Chams picture", size, false)?;
                let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
                texture.write(env, &encoder, (0, 0), size, &pixels)?;
                Some(texture)
            }
            None => None,
        };
        self.picture = Some(Picture { file, texture });
        Ok(())
    }
}

/// Runs a shader for each pixel of `canvas`.
fn fill(
    env: &mut Env,
    canvas: Canvas,
    pipeline: &Pipeline,
    bind: impl FnOnce(&mut Env, &RenderPass) -> Result<()>,
) -> Result<()> {
    gpu::render_pass(env, canvas, |env, pass| {
        pass.set_pipeline(env, pipeline)?;
        bind(env, pass)?;
        Ok(pass.draw(env, VERTICES, 1, 0, 0)?)
    })
}

/// Where the game draws the world.
fn scene<'local>(env: &mut Env<'local>) -> Result<RenderTarget<'local>> {
    let game_renderer = Minecraft::get_instance(env)?.game_renderer(env)?;
    Ok(game_renderer.main_render_target(env)?)
}

fn size(env: &mut Env, target: &RenderTarget) -> Result<(u32, u32)> {
    let (width, height) = (target.width(env)?, target.height(env)?);
    Ok((width.unsigned_abs(), height.unsigned_abs()))
}

fn picture_sampler<'local>(
    env: &mut Env<'local>,
    repeats: bool,
    filtering: Filtering,
) -> Result<GpuSampler<'local>> {
    let filter = match filtering {
        Filtering::Nearest => FilterMode::nearest(env)?,
        Filtering::Linear => FilterMode::linear(env)?,
    };
    let samplers = RenderSystem::get_sampler_cache(env)?;
    Ok(if repeats {
        samplers.get_repeat_filter_mode(env, &filter)?
    } else {
        samplers.get_clamp_to_edge_filter_mode(env, &filter)?
    })
}

fn floats(color: Color) -> [f32; 4] {
    [color.r, color.g, color.b, color.a].map(|channel| f32::from(channel) / 255.0)
}

/// The block `EffectData` of the shaders.
fn effect_data(effect: &Effect) -> [f32; 16] {
    let mut data = [0.0; 16];
    data[..8].copy_from_slice(&effect.params);
    data[8..12].copy_from_slice(&floats(effect.accent));
    // The last one, `Tagged`, stays 0: the silhouettes have only a color.
    data[12..15].copy_from_slice(&[effect.range, effect.opacity, effect.brightness]);
    data
}

/// The block `EffectView` of the shaders: the axes of the camera, and how much it sees.
#[allow(clippy::cast_precision_loss)]
fn effect_view(env: &mut Env, (width, height): (u32, u32)) -> Result<[f32; 16]> {
    let camera = Minecraft::get_instance(env)?
        .game_renderer(env)?
        .main_camera(env)?;
    let left = camera.left_vector(env)?;
    let up = camera.up_vector(env)?;
    let forward = camera.forward_vector(env)?;
    let mut view = [0.0; 16];
    for (row, (vector, sign)) in [(left, -1.0), (up, 1.0), (forward, 1.0)]
        .into_iter()
        .enumerate()
    {
        let vector = env.cast_local::<Vector3fc>(vector)?;
        let axis = [vector.x(env)?, vector.y(env)?, vector.z(env)?];
        for (column, value) in axis.into_iter().enumerate() {
            view[row * 4 + column] = value * sign;
        }
    }
    let tangent = (camera.get_fov(env)?.to_radians() / 2.0).tan();
    view[12] = tangent * width as f32 / height as f32;
    view[13] = tangent;
    Ok(view)
}
