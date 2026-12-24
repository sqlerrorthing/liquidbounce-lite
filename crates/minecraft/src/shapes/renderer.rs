//! The drawing itself.
//!
//! The GPU gets a few numbers for each shape, an [`Instance`]. The vertex shaders make the
//! corners of its triangles or lines from them.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;

use client::render::{Drawing, Picture, Shape};
use client::{DVec3, Mat4, Vec2, Vec3};
use configuration::Color;
use patchit::Result;
use patchit::prelude::*;

use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::com::mojang::renderpearl::api::GpuFormat;
use crate::com::mojang::renderpearl::api::pipeline::{
    BlendFunction, ColorTargetState, CompareOp, DepthStencilState, PrimitiveTopology,
};
use crate::com::mojang::renderpearl::api::textures::{FilterMode, GpuSampler};
use crate::com::mojang::renderpearl::api::vertex::VertexFormat;
use crate::gpu::{self, Bindings, Canvas, Pipeline, Shaders, Texture, Usage};

macro_rules! shader {
    ($name:literal) => {
        include_str!(concat!("shaders/", $name))
    };
}

/// The numbers of a shape. What they mean depends on its [`Material`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct Instance {
    /// The middle or a corner, relative to the camera.
    origin: [f32; 4],
    /// From the middle to the right edge.
    right: [f32; 4],
    /// From the middle to the upper edge.
    up: [f32; 4],
    color: [f32; 4],
    end_color: [f32; 4],
}

impl Instance {
    const ATTRIBUTES: [&str; 5] = ["Origin", "Right", "Up", "Color", "EndColor"];
}

/// How to draw a kind of shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Material {
    Box,
    BoxOutline,
    Disk,
    Circle,
    Tube,
    Picture,
    Heart,
    Torus,
    Triangle,
    TriangleOutline,
}

impl Material {
    fn vertex_shader(self) -> &'static str {
        match self {
            Self::Box => shader!("box.vert"),
            Self::BoxOutline => shader!("box_outline.vert"),
            Self::Disk | Self::Circle | Self::Picture | Self::Heart => shader!("plane.vert"),
            Self::Tube => shader!("tube.vert"),
            Self::Torus => shader!("torus.vert"),
            Self::Triangle => shader!("triangle.vert"),
            Self::TriangleOutline => shader!("triangle_outline.vert"),
        }
    }

    fn fragment_shader(self) -> &'static str {
        match self {
            Self::Disk => shader!("disk.frag"),
            Self::Circle => shader!("circle.frag"),
            Self::Picture => shader!("picture.frag"),
            Self::Heart => shader!("heart.frag"),
            Self::Torus => shader!("torus.frag"),
            Self::Box | Self::BoxOutline | Self::Tube | Self::Triangle | Self::TriangleOutline => {
                shader!("plain.frag")
            }
        }
    }

    /// How many corners the vertex shader makes of an instance.
    fn vertices(self) -> i32 {
        match self {
            Self::Box => 6 * 6,
            Self::BoxOutline => 12 * 2,
            Self::Disk | Self::Circle | Self::Picture | Self::Heart => 6,
            Self::Tube => 40 * 6,
            Self::Torus => 40 * 40 * 6,
            Self::Triangle => 3,
            Self::TriangleOutline => 3 * 2,
        }
    }

    fn is_outline(self) -> bool {
        matches!(self, Self::BoxOutline | Self::TriangleOutline)
    }

    /// The name of the texture that the fragment shader reads.
    fn sampler(self) -> Option<&'static str> {
        match self {
            Self::Picture => Some("Picture"),
            Self::Torus => Some("Screen"),
            _ => None,
        }
    }

    /// Makes a pipeline. If it is for `covered` shapes, it looks at what is in front of them.
    fn compile(self, env: &mut Env, covered: bool) -> Result<Pipeline> {
        let complete = |source: &str| {
            source
                .replace("#include \"instance.glsl\"", shader!("instance.glsl"))
                .replace("#include \"camera.glsl\"", shader!("camera.glsl"))
        };
        let shaders = Shaders {
            vertex: &complete(self.vertex_shader()),
            fragment: &complete(self.fragment_shader()),
        };
        let sampler = self.sampler();
        let bindings = Bindings {
            samplers: sampler.as_slice(),
            uniforms: &["Camera"],
            buffers: &[],
        };
        let name = format!("shapes/{self:?}").to_lowercase();
        gpu::pipeline(env, &name, shaders, bindings, |env, mut builder| {
            // Once for each instance, not for each vertex.
            let mut format = VertexFormat::builder(env, 1)?;
            let four_floats = GpuFormat::rgba32_float(env)?;
            for name in Instance::ATTRIBUTES {
                let name = env.new_string(name)?;
                format = format.add_attribute_string_gpu_format(env, &name, &four_floats)?;
            }
            let format = format.build(env)?;
            builder = builder.with_vertex_binding(env, 0, &format)?;

            let blend = BlendFunction::translucent(env)?;
            let blend = ColorTargetState::new_blend_function(env, &blend)?;
            builder = builder.with_color_target_state_color_target_state(env, &blend)?;
            if covered {
                // The game's depth is reversed.
                let closer = CompareOp::greater_than_or_equal(env)?;
                let is_solid = matches!(self, Self::Picture | Self::Torus);
                let depth = DepthStencilState::new_compare_op_bool(env, &closer, is_solid)?;
                builder = builder.with_depth_stencil_state_depth_stencil_state(env, &depth)?;
            }
            if self.is_outline() {
                let lines = PrimitiveTopology::debug_lines(env)?;
                builder = builder.with_primitive_topology(env, &lines)?;
            }
            Ok(builder.with_cull(env, self == Self::Torus)?)
        })
    }
}

/// Shapes that one call draws.
#[derive(Debug)]
struct Batch {
    material: Material,
    covered: bool,
    picture: Option<Picture>,
    instances: Vec<Instance>,
}

/// What to draw, in this order.
#[derive(Debug)]
pub(super) struct Batches(Vec<Batch>);

impl Batches {
    pub(super) const fn new() -> Self {
        Self(Vec::new())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn push(
        &mut self,
        material: Material,
        covered: bool,
        picture: Option<Picture>,
        instance: Instance,
    ) {
        if let Some(last) = self.0.last_mut()
            && (last.material, last.covered) == (material, covered)
            && last.picture == picture
        {
            last.instances.push(instance);
            return;
        }
        self.0.push(Batch {
            material,
            covered,
            picture,
            instances: vec![instance],
        });
    }

    /// Adds a shape in the world, which a camera sees from `eyes`.
    pub(super) fn add(&mut self, Drawing { shape, covered }: Drawing, eyes: DVec3) {
        let point = |point: DVec3, last: f32| (point - eyes).as_vec3().extend(last).to_array();
        let flat = |radius: f32, hole: f32| {
            let right = [radius, 0.0, 0.0, 1.0];
            let up = [0.0, 0.0, radius, hole / radius];
            (right, up)
        };
        let mut shown_picture = None;
        let (material, instance) = match shape {
            Shape::Box { area, color } | Shape::BoxOutline { area, color } => {
                let material = match shape {
                    Shape::Box { .. } => Material::Box,
                    _ => Material::BoxOutline,
                };
                let instance = Instance {
                    origin: point(area.min, 0.0),
                    right: area.size().as_vec3().extend(0.0).to_array(),
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                (material, instance)
            }
            Shape::Disk {
                center,
                radius,
                hole,
                inner_color,
                outer_color,
            } => {
                let (right, up) = flat(radius, hole);
                let instance = Instance {
                    origin: point(center, 0.0),
                    right,
                    up,
                    color: gpu::floats(outer_color),
                    end_color: gpu::floats(inner_color),
                };
                (Material::Disk, instance)
            }
            Shape::Circle {
                center,
                radius,
                color,
            } => {
                let (right, up) = flat(radius, 0.0);
                let instance = Instance {
                    origin: point(center, 0.0),
                    right,
                    up,
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                (Material::Circle, instance)
            }
            Shape::Tube {
                center,
                radius,
                height,
                bottom_color,
                top_color,
            } => {
                let instance = Instance {
                    origin: point(center, 0.0),
                    right: [0.0, 0.0, 0.0, radius],
                    up: [0.0, 0.0, 0.0, height],
                    color: gpu::floats(bottom_color),
                    end_color: gpu::floats(top_color),
                };
                (Material::Tube, instance)
            }
            Shape::Picture {
                picture,
                center,
                width,
                height,
                color,
            } => {
                shown_picture = Some(picture);
                let instance = Instance {
                    origin: point(center, 0.0),
                    right: (width / 2.0).extend(1.0).to_array(),
                    up: (height / 2.0).extend(0.0).to_array(),
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                (Material::Picture, instance)
            }
            Shape::Heart {
                center,
                right,
                size,
                fill,
                color,
            } => {
                /// How much wider than high a heart is.
                const PROPORTIONS: f32 = 1.093_836_3;

                let instance = Instance {
                    origin: point(center, 0.0),
                    right: (right * size * PROPORTIONS).extend(fill).to_array(),
                    up: (Vec3::Y * size).extend(0.0).to_array(),
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                (Material::Heart, instance)
            }
            Shape::Torus {
                center,
                radius,
                thickness,
                reflectivity,
                color,
            } => {
                let instance = Instance {
                    origin: point(center, reflectivity),
                    right: [0.0, 0.0, 0.0, radius],
                    up: [0.0, 0.0, 0.0, thickness],
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                (Material::Torus, instance)
            }
        };
        self.push(material, covered, shown_picture, instance);
    }

    /// Adds a triangle over the world.
    pub(super) fn add_triangle(&mut self, corners: [Vec2; 3], color: Color, outline_color: Color) {
        let [origin, right, up] = corners.map(|corner| [corner.x, corner.y, 0.0, 0.0]);
        for (material, color) in [
            (Material::Triangle, color),
            (Material::TriangleOutline, outline_color),
        ] {
            if color.a > 0 {
                let instance = Instance {
                    origin,
                    right,
                    up,
                    color: gpu::floats(color),
                    ..Instance::default()
                };
                self.push(material, false, None, instance);
            }
        }
    }
}

pub(super) struct Renderer {
    pipelines: HashMap<(Material, bool), Pipeline>,
    /// `None` for files that cannot be read.
    pictures: HashMap<Picture, Option<Texture>>,
    /// The screen without the shapes, for those that mirror it.
    screen: Option<Texture>,
    /// Blends the pixels of a texture.
    sampler: Global<GpuSampler<'static>>,
}

impl Renderer {
    pub(super) fn new(env: &mut Env) -> Result<Self> {
        let linear = FilterMode::linear(env)?;
        let sampler =
            RenderSystem::get_sampler_cache(env)?.get_clamp_to_edge_filter_mode(env, &linear)?;
        Ok(Self {
            pipelines: HashMap::new(),
            pictures: HashMap::new(),
            screen: None,
            sampler: env.new_global_ref(&sampler)?,
        })
    }

    pub(super) fn draw(
        &mut self,
        env: &mut Env,
        Batches(batches): &Batches,
        view: Mat4,
        projection: Mat4,
    ) -> Result<()> {
        let scene = gpu::scene(env)?;
        let mut instances = Vec::with_capacity(batches.len());
        for batch in batches {
            instances.push(gpu::upload(env, &batch.instances, Usage::Vertices)?);
            if let Entry::Vacant(entry) = self.pipelines.entry((batch.material, batch.covered)) {
                entry.insert(batch.material.compile(env, batch.covered)?);
            }
            if let Some(picture) = &batch.picture {
                self.load(env, picture)?;
            }
        }
        if batches
            .iter()
            .any(|batch| batch.material == Material::Torus)
        {
            let size = gpu::size(env, &scene)?;
            let screen = Texture::sized(&mut self.screen, env, "mirrored screen", size, false)?;
            screen.target().copy_color_from(env, &scene)?;
        }
        let matrices = [view.to_cols_array(), projection.to_cols_array()];
        let camera = gpu::upload(env, matrices.as_flattened(), Usage::Uniform)?;

        let canvas = Canvas {
            color: &scene.get_color_texture_view(env)?,
            depth: Some(&scene.get_depth_texture_view(env)?),
            clear: false,
        };
        gpu::render_pass(env, canvas, |env, pass| {
            for (batch, instances) in batches.iter().zip(&instances) {
                let texture = match &batch.picture {
                    Some(picture) => self.pictures.get(picture).and_then(Option::as_ref),
                    None => self.screen.as_ref(),
                };
                let sampler = batch.material.sampler();
                let Some(pipeline) = self.pipelines.get(&(batch.material, batch.covered)) else {
                    continue;
                };
                pass.set_pipeline(env, pipeline)?;
                gpu::bind_uniform(env, pass, "Camera", &camera)?;
                match (sampler, texture) {
                    (Some(name), Some(texture)) => {
                        let texture = texture.color(env)?;
                        gpu::bind_texture(env, pass, name, &texture, &self.sampler)?;
                    }
                    // The picture cannot be read.
                    (Some(_), None) => continue,
                    (None, _) => {}
                }
                pass.set_vertex_buffer(env, 0, instances)?;
                let count = i32::try_from(batch.instances.len()).unwrap_or(i32::MAX);
                pass.draw(env, batch.material.vertices(), count, 0, 0)?;
            }
            Ok(())
        })
    }

    /// Reads a picture, unless that is done.
    fn load(&mut self, env: &mut Env, picture: &Picture) -> Result<()> {
        if self.pictures.contains_key(picture) {
            return Ok(());
        }
        let pixels = match picture {
            Picture::Glow => image::load_from_memory(include_bytes!("pictures/glow.png")),
            Picture::Marker1 => image::load_from_memory(include_bytes!("pictures/marker1.png")),
            Picture::Marker2 => image::load_from_memory(include_bytes!("pictures/marker2.png")),
            Picture::File(file) => {
                // The user has chosen another file.
                let is_file = |picture: &Picture, _: &mut _| matches!(picture, Picture::File(_));
                for (_, old) in self.pictures.extract_if(is_file) {
                    if let Some(old) = old {
                        old.free(env)?;
                    }
                }
                image::open(Path::new(file))
            }
        };
        let texture = match pixels {
            Ok(pixels) => {
                let pixels = pixels.into_rgba8();
                let size = pixels.dimensions();
                Some(Texture::from_pixels(env, "picture", size, &pixels)?)
            }
            Err(error) => {
                eprintln!("[liquidbounce] cannot read the picture {picture:?}: {error}");
                None
            }
        };
        self.pictures.insert(picture.clone(), texture);
        Ok(())
    }
}
