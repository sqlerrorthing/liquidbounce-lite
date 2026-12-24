//! Drawing with the game's own GPU device, so it does not matter whether that is OpenGL or
//! Vulkan.
//!
//! All of this runs on the game's thread.

use std::fmt;
use std::sync::OnceLock;

use configuration::Color;
use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy, Opcode};
use patchit::jni::objects::JByteBuffer;
use patchit::jni::{JValue, jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Error, Result};

use crate::com::mojang::blaze3d::pipeline::{PipelineCache, RenderTarget, TextureTarget};
use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::com::mojang::renderpearl::api::GpuFormat;
use crate::com::mojang::renderpearl::api::buffers::{GpuBuffer, GpuBufferSlice};
use crate::com::mojang::renderpearl::api::commands::{CommandEncoder, RenderPass};
use crate::com::mojang::renderpearl::api::pipeline::{
    BindGroupLayout, CompiledRenderPipeline, PrimitiveTopology, RenderPipeline,
    RenderPipeline_Builder, RenderPipeline_Snippet, ShaderSource, UniformType,
};
use crate::com::mojang::renderpearl::api::textures::{GpuSampler, GpuTextureView};
use crate::com::mojang::renderpearl::util::UncheckedAutoCloseable;
use crate::java::define_class;
use crate::net::minecraft::client::Minecraft;

pub type Pipeline = Global<CompiledRenderPipeline<'static>>;

/// The sources of the shaders of one pipeline.
#[derive(Debug, Clone, Copy)]
pub struct Shaders<'a> {
    pub vertex: &'a str,
    pub fragment: &'a str,
}

/// What shaders read besides vertices, by the names in their sources.
#[derive(Debug, Clone, Copy)]
pub struct Bindings<'a> {
    pub samplers: &'a [&'a str],
    pub uniforms: &'a [&'a str],
    /// Each is a `samplerBuffer`, for [`vectors`].
    pub buffers: &'a [&'a str],
}

/// Makes a pipeline that draws triangles; `configure` sets the rest.
pub fn pipeline(
    env: &mut Env,
    name: &str,
    shaders: Shaders,
    bindings: Bindings,
    configure: impl for<'local> FnOnce(
        &mut Env<'local>,
        RenderPipeline_Builder<'local>,
    ) -> Result<RenderPipeline_Builder<'local>>,
) -> Result<Pipeline> {
    env.with_local_frame(64, |env| {
        let mut layout = BindGroupLayout::builder(env)?;
        let sampler = UniformType::combined_image_sampler(env)?;
        let uniform = UniformType::uniform_buffer(env)?;
        for (names, kind) in [(bindings.samplers, sampler), (bindings.uniforms, uniform)] {
            for name in names {
                let name = env.new_string(name)?;
                layout = layout.with_uniform_string_uniform_type(env, &name, &kind)?;
            }
        }
        let buffer = UniformType::texel_buffer(env)?;
        let four_floats = GpuFormat::rgba32_float(env)?;
        for name in bindings.buffers {
            let name = env.new_string(name)?;
            layout = layout.with_uniform_string_uniform_type_gpu_format(
                env,
                &name,
                &buffer,
                &four_floats,
            )?;
        }
        let layout = layout.build(env)?;

        let label = env.new_string(format!("liquidbounce/{name}"))?;
        let triangles = PrimitiveTopology::triangles(env)?;
        let snippets =
            JObjectArray::<RenderPipeline_Snippet>::new(env, 0, RenderPipeline_Snippet::null())?;
        let builder = RenderPipeline::builder(env, &snippets)?
            .with_location_string(env, &label)?
            .with_vertex_shader_string(env, &label)?
            .with_fragment_shader_string(env, &label)?
            .with_bind_group_layout(env, &layout)?
            .with_primitive_topology(env, &triangles)?
            .with_cull(env, false)?;
        let pipeline = configure(env, builder)?.build(env)?;

        // A cache of its own: the game's forgets everything when the resources are loaded
        // again.
        let source = source(env, shaders)?;
        let device = RenderSystem::get_device(env)?;
        let compiled = PipelineCache::new(env, &device, &source)?.get2(env, &pipeline)?;
        if compiled.is_null() {
            return Err(Error::msg(format!(
                "the shaders of {name} do not compile, see the game's log"
            )));
        }
        Ok(env.new_global_ref(&compiled)?)
    })
}

/// What a render pass draws on.
#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub color: &'a GpuTextureView<'a>,
    pub depth: Option<&'a GpuTextureView<'a>>,
    /// Starts with nothing instead of what is there.
    pub clear: bool,
}

impl fmt::Debug for Canvas<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Canvas")
            .field("clear", &self.clear)
            .field("has_depth", &self.depth.is_some())
            .finish_non_exhaustive()
    }
}

/// Runs `draw` with a render pass. It is closed also after an error: the game cannot draw
/// anything else as long as it is open.
pub fn render_pass(
    env: &mut Env,
    canvas: Canvas,
    draw: impl for<'local> FnOnce(&mut Env<'local>, &RenderPass<'local>) -> Result<()>,
) -> Result<()> {
    env.with_local_frame(64, |env| {
        let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
        let helper = helper(env)?;
        let no_depth = JObject::null();
        let depth = canvas.depth.map_or(&no_depth, |depth| depth.as_ref());
        let pass = env
            .call_method(
                helper,
                jni_str!(jni = patchit::jni, "begin"),
                jni_sig!(
                    jni = patchit::jni,
                    "(Lcom/mojang/renderpearl/api/commands/CommandEncoder;Lcom/mojang/renderpearl/api/textures/GpuTextureView;ZLcom/mojang/renderpearl/api/textures/GpuTextureView;)Lcom/mojang/renderpearl/api/commands/RenderPass;"
                ),
                &[
                    JValue::Object(&encoder),
                    JValue::Object(canvas.color),
                    JValue::Bool(canvas.clear),
                    JValue::Object(depth),
                ],
            )?
            .l()?;
        let pass = env.cast_local::<RenderPass>(pass)?;
        let drawn = draw(env, &pass);
        let failure = env.exception_occurred();
        env.exception_clear();
        AsRef::<UncheckedAutoCloseable>::as_ref(&pass).close(env)?;
        if let Some(failure) = failure {
            env.throw(failure)?;
        }
        drawn
    })
}

pub fn bind_texture(
    env: &mut Env,
    pass: &RenderPass,
    name: &str,
    texture: &GpuTextureView,
    sampler: &GpuSampler,
) -> Result<()> {
    let name = env.new_string(name)?;
    Ok(pass.set_uniform_string_gpu_texture_view_gpu_sampler(env, &name, texture, sampler)?)
}

/// Fills a uniform block with `values`, in std140 layout.
pub fn bind_uniform(
    env: &mut Env,
    pass: &RenderPass,
    name: &str,
    values: &GpuBufferSlice,
) -> Result<()> {
    let name = env.new_string(name)?;
    Ok(pass.set_uniform_string_gpu_buffer_slice(env, &name, values)?)
}

pub fn bind_buffer(
    env: &mut Env,
    pass: &RenderPass,
    name: &str,
    vectors: &GpuBuffer,
) -> Result<()> {
    let name = env.new_string(name)?;
    Ok(pass.set_uniform_string_gpu_buffer(env, &name, vectors)?)
}

/// A picture on the GPU.
pub struct Texture {
    target: Global<TextureTarget<'static>>,
    size: (u32, u32),
}

impl fmt::Debug for Texture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Texture")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Texture {
    pub fn new(env: &mut Env, name: &str, size: (u32, u32), has_depth: bool) -> Result<Self> {
        let label = env.new_string(format!("LiquidBounce {name}"))?;
        let color = GpuFormat::rgba8_unorm(env)?;
        let depth = if has_depth {
            GpuFormat::d32_float(env)?
        } else {
            GpuFormat::null()
        };
        let (width, height) = (int(size.0), int(size.1));
        let target = TextureTarget::new(env, &label, width, height, &color, &depth)?;
        let target = env.new_global_ref(&target)?;
        Ok(Self { target, size })
    }

    /// A picture from RGBA rows.
    pub fn from_pixels(env: &mut Env, name: &str, size: (u32, u32), pixels: &[u8]) -> Result<Self> {
        let texture = Self::new(env, name, size, false)?;
        let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
        texture.write(env, &encoder, (0, 0), size, pixels)?;
        Ok(texture)
    }

    /// The texture in `slot`, made anew if its size has to change.
    pub fn sized<'a>(
        slot: &'a mut Option<Self>,
        env: &mut Env,
        name: &str,
        size: (u32, u32),
        has_depth: bool,
    ) -> Result<&'a Self> {
        if let Some(old) = slot.take_if(|texture| texture.size != size) {
            old.free(env)?;
        }
        match slot {
            Some(texture) => Ok(texture),
            None => Ok(slot.insert(Self::new(env, name, size, has_depth)?)),
        }
    }

    pub fn free(self, env: &mut Env) -> Result<()> {
        Ok(self.target().destroy_buffers(env)?)
    }

    pub fn target(&self) -> &RenderTarget<'static> {
        (*self.target).as_ref()
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn color<'local>(&self, env: &mut Env<'local>) -> Result<GpuTextureView<'local>> {
        Ok(self.target().get_color_texture_view(env)?)
    }

    pub fn depth<'local>(&self, env: &mut Env<'local>) -> Result<GpuTextureView<'local>> {
        Ok(self.target().get_depth_texture_view(env)?)
    }

    /// Changes the pixels of an area, from RGBA rows.
    pub fn write(
        &self,
        env: &mut Env,
        encoder: &CommandEncoder,
        (left, top): (u32, u32),
        (width, height): (u32, u32),
        pixels: &[u8],
    ) -> Result<()> {
        let texture = self.target().get_color_texture(env)?;
        // SAFETY: the buffer is only read in this call, see `buffer`.
        let pixels = unsafe { buffer(env, pixels)? };
        encoder.write_to_texture_gpu_texture_byte_buffer_int_int_int_int_int_int(
            env,
            &texture,
            &pixels,
            0,
            0,
            int(left),
            int(top),
            int(width),
            int(height),
        )?;
        Ok(())
    }
}

/// What data on the GPU is for.
#[derive(Debug, Clone, Copy)]
pub enum Usage {
    Vertices,
    Uniform,
}

/// Copies `data` into memory of the GPU that is free again after this frame.
pub fn upload<'local, T>(
    env: &mut Env<'local>,
    data: &[T],
    usage: Usage,
) -> Result<GpuBufferSlice<'local>> {
    let (usage, alignment) = match usage {
        // `GpuBuffer.USAGE_VERTEX`, of vectors with four floats.
        Usage::Vertices => (1 << 5, 16),
        // `GpuBuffer.USAGE_UNIFORM`, and the most that a device may ask for.
        Usage::Uniform => (1 << 7, 256),
    };
    // SAFETY: the buffer is only read in this call, see `buffer`.
    let data = unsafe { buffer(env, data)? };
    let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
    let memory = encoder.transient_memory(env)?;
    Ok(memory.upload_gpu_byte_buffer_long_int(env, &data, alignment, usage)?)
}

/// Copies `data` to the GPU, for shaders that look for vectors in it by themselves. These
/// can only have a buffer as a whole, so it is not in the memory of [`upload`]. It has to be
/// closed, which can be done right after the pass that uses it.
pub fn vectors<'local>(env: &mut Env<'local>, data: &[[f32; 4]]) -> Result<GpuBuffer<'local>> {
    // `GpuBuffer.USAGE_UNIFORM_TEXEL_BUFFER`.
    const USAGE: i32 = 1 << 8;
    // SAFETY: the buffer is only read in this call, see `buffer`.
    let data = unsafe { buffer(env, data)? };
    let device = RenderSystem::get_device(env)?;
    let label = helper(env)?;
    Ok(device.create_buffer_supplier_int_byte_buffer(env, label, USAGE, &data)?)
}

/// A view of `data` for Java.
///
/// # Safety
/// Java must not use the buffer when `data` is gone, and must not write to it. The game's
/// encoder copies what it is given before it returns, with OpenGL and with Vulkan.
unsafe fn buffer<'local, T>(env: &mut Env<'local>, data: &[T]) -> Result<JByteBuffer<'local>> {
    let (start, length) = (data.as_ptr().cast_mut().cast(), size_of_val(data));
    // SAFETY: the caller keeps `data`.
    Ok(unsafe { env.new_direct_byte_buffer(start, length)? })
}

/// Where the game draws the world.
pub fn scene<'local>(env: &mut Env<'local>) -> Result<RenderTarget<'local>> {
    let game_renderer = Minecraft::get_instance(env)?.game_renderer(env)?;
    Ok(game_renderer.main_render_target(env)?)
}

pub fn size(env: &mut Env, target: &RenderTarget) -> Result<(u32, u32)> {
    let (width, height) = (target.width(env)?, target.height(env)?);
    Ok((width.unsigned_abs(), height.unsigned_abs()))
}

/// The channels of a color for a shader.
pub fn floats(color: Color) -> [f32; 4] {
    [color.r, color.g, color.b, color.a].map(|channel| f32::from(channel) / 255.0)
}

pub fn int(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// Any object of our class, for the methods that need no sources.
fn helper(env: &mut Env) -> Result<&'static Global<JObject<'static>>> {
    static HELPER: OnceLock<Global<JObject<'static>>> = OnceLock::new();
    if let Some(helper) = HELPER.get() {
        return Ok(helper);
    }
    let shaders = Shaders {
        vertex: "",
        fragment: "",
    };
    let helper = source(env, shaders)?;
    let helper = env.new_global_ref(AsRef::<JObject>::as_ref(&helper))?;
    Ok(HELPER.get_or_init(|| helper))
}

fn source<'local>(env: &mut Env<'local>, shaders: Shaders) -> Result<ShaderSource<'local>> {
    static CLASS: OnceLock<Global<JClass<'static>>> = OnceLock::new();
    let class = match CLASS.get() {
        Some(class) => class,
        None => {
            let class = define_shaders(env)?;
            let class = env.new_global_ref(class)?;
            CLASS.get_or_init(|| class)
        }
    };
    let vertex = env.new_string(shaders.vertex)?;
    let fragment = env.new_string(shaders.fragment)?;
    let source = env.new_object(
        class,
        jni_sig!(
            jni = patchit::jni,
            "(Ljava/lang/String;Ljava/lang/String;)V"
        ),
        &[JValue::Object(&vertex), JValue::Object(&fragment)],
    )?;
    Ok(env.cast_local::<ShaderSource>(source)?)
}

/// Makes the class for what the game wants to have from Java: the sources of the shaders,
/// the name of a render pass, and what a pass starts with.
fn define_shaders<'local>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    const PUBLIC: AccessFlags = AccessFlags::PUBLIC;
    const NAME: &str = "liquidbounce/Shaders";
    const STRING: &str = "Ljava/lang/String;";
    const TYPE: &str = "com/mojang/renderpearl/api/pipeline/ShaderType";

    let bytes = ClassBuilder::new(NAME)
        .implements("com/mojang/renderpearl/api/pipeline/ShaderSource")
        .implements("java/util/function/Supplier")
        .field(PUBLIC, "vertex", STRING)
        .field(PUBLIC, "fragment", STRING)
        .method(PUBLIC, "<init>", "(Ljava/lang/String;Ljava/lang/String;)V", |code| {
            code.aload(0)
                .invokespecial("java/lang/Object", "<init>", "()V")
                .aload(0)
                .aload(1)
                .putfield(NAME, "vertex", STRING)
                .aload(0)
                .aload(2)
                .putfield(NAME, "fragment", STRING)
                .return_();
        })
        .method(
            PUBLIC,
            "getShader",
            "(Lnet/minecraft/resources/Identifier;Lcom/mojang/renderpearl/api/pipeline/ShaderType;)Ljava/lang/String;",
            |code| {
                let fragment = code.new_label();
                code.aload(2)
                    .getstatic(TYPE, "VERTEX", "Lcom/mojang/renderpearl/api/pipeline/ShaderType;")
                    .jump(Opcode::IfAcmpne, fragment)
                    .aload(0)
                    .getfield(NAME, "vertex", STRING)
                    .areturn()
                    .place(fragment)
                    .aload(0)
                    .getfield(NAME, "fragment", STRING)
                    .areturn();
            },
        )
        // The shaders include nothing.
        .method(
            PUBLIC,
            "getInclude",
            "(Lnet/minecraft/resources/Identifier;)Lcom/mojang/renderpearl/api/pipeline/ShaderSource$CachedIncludeSource;",
            |code| {
                code.aconst_null().areturn();
            },
        )
        .method(PUBLIC, "close", "()V", |code| {
            code.return_();
        })
        .method(PUBLIC, "get", "()Ljava/lang/Object;", |code| {
            code.ldc("LiquidBounce").areturn();
        })
        .method(
            PUBLIC,
            "begin",
            "(Lcom/mojang/renderpearl/api/commands/CommandEncoder;Lcom/mojang/renderpearl/api/textures/GpuTextureView;ZLcom/mojang/renderpearl/api/textures/GpuTextureView;)Lcom/mojang/renderpearl/api/commands/RenderPass;",
            |code| {
                let keep = code.new_label();
                let create = code.new_label();
                let has_depth = code.new_label();
                code.iload(3).jump(Opcode::Ifeq, keep);
                code.new_("org/joml/Vector4f").dup();
                code.fconst(0.0).fconst(0.0).fconst(0.0).fconst(0.0);
                code.invokespecial("org/joml/Vector4f", "<init>", "(FFFF)V")
                    .invokestatic(
                        "java/util/Optional",
                        "of",
                        "(Ljava/lang/Object;)Ljava/util/Optional;",
                    )
                    .astore(5)
                    // The game's depth is reversed: 0 is the farthest.
                    .dconst(0.0)
                    .invokestatic(
                        "java/util/OptionalDouble",
                        "of",
                        "(D)Ljava/util/OptionalDouble;",
                    )
                    .astore(6)
                    .jump(Opcode::Goto, create)
                    .place(keep)
                    .invokestatic("java/util/Optional", "empty", "()Ljava/util/Optional;")
                    .astore(5)
                    .invokestatic(
                        "java/util/OptionalDouble",
                        "empty",
                        "()Ljava/util/OptionalDouble;",
                    )
                    .astore(6)
                    .place(create)
                    .aload(1)
                    .aload(0)
                    .aload(2)
                    .aload(5)
                    .aload(4)
                    .jump(Opcode::Ifnonnull, has_depth)
                    .invokeinterface(
                        "com/mojang/renderpearl/api/commands/CommandEncoder",
                        "createRenderPass",
                        "(Ljava/util/function/Supplier;Lcom/mojang/renderpearl/api/textures/GpuTextureView;Ljava/util/Optional;)Lcom/mojang/renderpearl/api/commands/RenderPass;",
                    )
                    .areturn()
                    .place(has_depth)
                    .aload(4)
                    .aload(6)
                    .invokeinterface(
                        "com/mojang/renderpearl/api/commands/CommandEncoder",
                        "createRenderPass",
                        "(Ljava/util/function/Supplier;Lcom/mojang/renderpearl/api/textures/GpuTextureView;Ljava/util/Optional;Lcom/mojang/renderpearl/api/textures/GpuTextureView;Ljava/util/OptionalDouble;)Lcom/mojang/renderpearl/api/commands/RenderPass;",
                    )
                    .areturn();
            },
        )
        .to_bytes(&Hierarchy::new())
        .map_err(|error| Error::msg(format!("cannot make the class for shaders: {error}")))?;
    define_class(
        env,
        jni_str!(jni = patchit::jni, "liquidbounce/Shaders"),
        &bytes,
    )
}
