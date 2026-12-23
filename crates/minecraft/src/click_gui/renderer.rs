//! Draws the GUI with the game's own GPU device, so it does not matter whether that is
//! OpenGL or Vulkan.
//!
//! A new [`Frame`] is drawn into a texture, with one call for all of it. The game shows that
//! texture until there is another one.

use gui::{BACKDROP, FRAGMENT_SHADER, Frame, Instance, Pose, Upload, VERTEX_SHADER};
use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy, Opcode};
use patchit::jni::objects::{JByteBuffer, JObjectArray};
use patchit::jni::{JValue, jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Error, Result};

use super::int;
use crate::com::mojang::blaze3d::pipeline::{PipelineCache, RenderTarget, TextureTarget};
use crate::com::mojang::blaze3d::systems::RenderSystem;
use crate::com::mojang::renderpearl::api::GpuFormat;
use crate::com::mojang::renderpearl::api::buffers::GpuBufferSlice;
use crate::com::mojang::renderpearl::api::commands::{CommandEncoder, RenderPass};
use crate::com::mojang::renderpearl::api::pipeline::{
    BindGroupLayout, BlendFunction, ColorTargetState, CompiledRenderPipeline, PrimitiveTopology,
    RenderPipeline, RenderPipeline_Snippet, ShaderSource, UniformType,
};
use crate::com::mojang::renderpearl::api::textures::{FilterMode, GpuSampler};
use crate::com::mojang::renderpearl::api::vertex::VertexFormat;
use crate::com::mojang::renderpearl::util::UncheckedAutoCloseable;
use crate::java::define_class;
use crate::net::minecraft::client::gui::GuiGraphicsExtractor;
use crate::net::minecraft::client::renderer::RenderPipelines;

/// `GpuBuffer.USAGE_VERTEX`.
const USAGE_VERTEX: i32 = 1 << 5;
/// Of four floats.
const ALIGNMENT: i64 = 16;
/// The corners of two triangles.
const VERTICES: i32 = 6;

pub(super) struct Renderer {
    pipeline: Global<CompiledRenderPipeline<'static>>,
    /// Takes the pixels as they are.
    sampler: Global<GpuSampler<'static>>,
    /// Blends them, for the picture in another size.
    smooth: Global<GpuSampler<'static>>,
    /// Of the class from [`define_helper`].
    helper: Global<JObject<'static>>,
    /// The texture with the glyphs and icons.
    sprites: Option<Texture>,
    picture: Option<Texture>,
}

struct Texture {
    target: Global<TextureTarget<'static>>,
    size: (u32, u32),
}

impl Renderer {
    pub(super) fn new(env: &mut Env) -> Result<Self> {
        let helper = define_helper(env)?;
        let helper = env.new_object(helper, jni_sig!(jni = patchit::jni, "()V"), &[])?;
        let shaders = env.new_local_ref(&helper)?;
        let shaders = env.cast_local::<ShaderSource>(shaders)?;

        let device = RenderSystem::get_device(env)?;
        let pipeline = pipeline(env)?;
        // One of its own: the game's forgets everything when the resources are loaded again.
        let compiled = PipelineCache::new(env, &device, &shaders)?.get2(env, &pipeline)?;
        if compiled.is_null() {
            return Err(Error::msg(
                "the GUI's shaders do not compile, see the game's log",
            ));
        }
        let samplers = RenderSystem::get_sampler_cache(env)?;
        let (nearest, linear) = (FilterMode::nearest(env)?, FilterMode::linear(env)?);
        let sampler = samplers.get_clamp_to_edge_filter_mode(env, &nearest)?;
        let smooth = samplers.get_clamp_to_edge_filter_mode(env, &linear)?;
        Ok(Self {
            pipeline: env.new_global_ref(&compiled)?,
            sampler: env.new_global_ref(&sampler)?,
            smooth: env.new_global_ref(&smooth)?,
            helper: env.new_global_ref(&helper)?,
            sprites: None,
            picture: None,
        })
    }

    /// Draws `frame` into the picture. An empty one leaves the picture as it was, and
    /// returns `false`.
    pub(super) fn draw(&mut self, env: &mut Env, frame: &Frame) -> Result<bool> {
        let encoder = RenderSystem::get_device(env)?.create_command_encoder(env)?;
        let atlas_size = (frame.atlas_size, frame.atlas_size);
        let sprites = Texture::sized(&mut self.sprites, env, "sprites", atlas_size)?;
        for upload in &frame.uploads {
            // Text brings hundreds of them.
            env.with_local_frame(8, |env| sprites.write(env, &encoder, upload))?;
        }

        if frame.width == 0 || frame.height == 0 || frame.instances.is_empty() {
            // The window is minimized, or the GUI is closed.
            return Ok(false);
        }
        let picture = (frame.width, frame.height);
        let picture = Texture::sized(&mut self.picture, env, "picture", picture)?;
        let instances = upload_instances(env, &encoder, &frame.instances)?;
        let view = AsRef::<RenderTarget>::as_ref(&*picture.target).get_color_texture_view(env)?;
        let pass = env
            .call_method(
                &self.helper,
                jni_str!(jni = patchit::jni, "begin"),
                jni_sig!(
                    jni = patchit::jni,
                    "(Lcom/mojang/renderpearl/api/commands/CommandEncoder;Lcom/mojang/renderpearl/api/textures/GpuTextureView;)Lcom/mojang/renderpearl/api/commands/RenderPass;"
                ),
                &[JValue::Object(&encoder), JValue::Object(&view)],
            )?
            .l()?;
        let pass = env.cast_local::<RenderPass>(pass)?;
        let drawn = self.draw_instances(env, &pass, &instances, frame.instances.len());
        // The game cannot draw anything else as long as it is open, so also after an error.
        let failure = env.exception_occurred();
        env.exception_clear();
        AsRef::<UncheckedAutoCloseable>::as_ref(&pass).close(env)?;
        if let Some(failure) = failure {
            env.throw(failure)?;
        }
        drawn.map(|()| true)
    }

    fn draw_instances(
        &self,
        env: &mut Env,
        pass: &RenderPass,
        instances: &GpuBufferSlice,
        count: usize,
    ) -> Result<()> {
        let Some(sprites) = &self.sprites else {
            return Ok(());
        };
        let sprites =
            AsRef::<RenderTarget>::as_ref(&*sprites.target).get_color_texture_view(env)?;
        let name = env.new_string("Sprites")?;
        pass.set_pipeline(env, &self.pipeline)?;
        pass.set_uniform_string_gpu_texture_view_gpu_sampler(env, &name, &sprites, &self.sampler)?;
        pass.set_vertex_buffer(env, 0, instances)?;
        pass.draw(
            env,
            VERTICES,
            i32::try_from(count).unwrap_or(i32::MAX),
            0,
            0,
        )?;
        Ok(())
    }

    /// Dims what the game has drawn so far, and lays the picture over it.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )]
    pub(super) fn show(
        &self,
        env: &mut Env,
        graphics: &GuiGraphicsExtractor,
        Pose { scale, opacity }: Pose,
    ) -> Result<()> {
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        let (width, height) = (graphics.gui_width(env)?, graphics.gui_height(env)?);
        let alpha = |of: u32| (of as f32 * opacity).round() as u32;
        let backdrop = (alpha(BACKDROP >> 24) << 24) | (BACKDROP & 0x00FF_FFFF);
        graphics.fill_int_int_int_int_int(env, 0, 0, width, height, backdrop.cast_signed())?;

        let view = AsRef::<RenderTarget>::as_ref(&*picture.target).get_color_texture_view(env)?;
        let pipeline = RenderPipelines::gui_textured_premultiplied_alpha(env)?;
        // The colors are multiplied by the alpha, so all channels fade.
        let tint = u32::from_ne_bytes([alpha(255) as u8; 4]).cast_signed();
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

impl Texture {
    /// The texture in `slot`, made anew if its size has to change.
    fn sized<'a>(
        slot: &'a mut Option<Self>,
        env: &mut Env,
        name: &str,
        size: (u32, u32),
    ) -> Result<&'a Self> {
        if let Some(old) = slot.take_if(|texture| texture.size != size) {
            AsRef::<RenderTarget>::as_ref(&*old.target).destroy_buffers(env)?;
        }
        if slot.is_none() {
            let label = env.new_string(format!("LiquidBounce ClickGUI {name}"))?;
            let color = GpuFormat::rgba8_unorm(env)?;
            let (width, height) = (int(size.0), int(size.1));
            let target = TextureTarget::new(env, &label, width, height, &color, GpuFormat::null())?;
            let target = env.new_global_ref(&target)?;
            return Ok(slot.insert(Self { target, size }));
        }
        slot.as_ref().ok_or_else(|| Error::msg("no texture"))
    }

    fn write(&self, env: &mut Env, encoder: &CommandEncoder, upload: &Upload) -> Result<()> {
        let texture = AsRef::<RenderTarget>::as_ref(&*self.target).get_color_texture(env)?;
        // SAFETY: the buffer is only read in this call, see `buffer`.
        let pixels = unsafe { buffer(env, &upload.pixels)? };
        let area = upload.area;
        encoder.write_to_texture_gpu_texture_byte_buffer_int_int_int_int_int_int(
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
}

/// Copies the instances into memory of the GPU that is free again after this frame.
fn upload_instances<'local>(
    env: &mut Env<'local>,
    encoder: &CommandEncoder,
    instances: &[Instance],
) -> Result<GpuBufferSlice<'local>> {
    // SAFETY: the buffer is only read in this call, see `buffer`.
    let data = unsafe { buffer(env, instances)? };
    let memory = encoder.transient_memory(env)?;
    Ok(memory.upload_gpu_byte_buffer_long_int(env, &data, ALIGNMENT, USAGE_VERTEX)?)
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

/// How to draw [`Instance`]s.
fn pipeline<'local>(env: &mut Env<'local>) -> Result<RenderPipeline<'local>> {
    // Once for each instance, not for each vertex.
    let mut format = VertexFormat::builder(env, 1)?;
    let four_floats = GpuFormat::rgba32_float(env)?;
    for name in Instance::ATTRIBUTES {
        let name = env.new_string(name)?;
        format = format.add_attribute_string_gpu_format(env, &name, &four_floats)?;
    }
    let format = format.build(env)?;

    let sprites = env.new_string("Sprites")?;
    let sampler = UniformType::combined_image_sampler(env)?;
    let layout = BindGroupLayout::builder(env)?
        .with_uniform_string_uniform_type(env, &sprites, &sampler)?
        .build(env)?;

    let name = env.new_string("liquidbounce/click_gui")?;
    let blend = BlendFunction::translucent_premultiplied_alpha(env)?;
    let blend = ColorTargetState::new_blend_function(env, &blend)?;
    let triangles = PrimitiveTopology::triangles(env)?;
    let snippets =
        JObjectArray::<RenderPipeline_Snippet>::new(env, 0, RenderPipeline_Snippet::null())?;
    Ok(RenderPipeline::builder(env, &snippets)?
        .with_location_string(env, &name)?
        .with_vertex_shader_string(env, &name)?
        .with_fragment_shader_string(env, &name)?
        .with_vertex_binding(env, 0, &format)?
        .with_bind_group_layout(env, &layout)?
        .with_color_target_state_color_target_state(env, &blend)?
        .with_primitive_topology(env, &triangles)?
        .with_cull(env, false)?
        .build(env)?)
}

/// Makes the class for what the game wants to have from Java: the sources of the shaders,
/// the name of a render pass, and the color that a pass starts with.
fn define_helper<'local>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    const PUBLIC: AccessFlags = AccessFlags::PUBLIC;
    const TYPE: &str = "com/mojang/renderpearl/api/pipeline/ShaderType";

    let bytes = ClassBuilder::new("liquidbounce/ClickGuiShaders")
        .implements("com/mojang/renderpearl/api/pipeline/ShaderSource")
        .implements("java/util/function/Supplier")
        .default_constructor()
        .method(
            PUBLIC,
            "getShader",
            "(Lnet/minecraft/resources/Identifier;Lcom/mojang/renderpearl/api/pipeline/ShaderType;)Ljava/lang/String;",
            |code| {
                let fragment = code.new_label();
                code.aload(2)
                    .getstatic(TYPE, "VERTEX", "Lcom/mojang/renderpearl/api/pipeline/ShaderType;")
                    .jump(Opcode::IfAcmpne, fragment)
                    .ldc(VERTEX_SHADER)
                    .areturn()
                    .place(fragment)
                    .ldc(FRAGMENT_SHADER)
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
            code.ldc("LiquidBounce ClickGUI").areturn();
        })
        .method(
            PUBLIC,
            "begin",
            "(Lcom/mojang/renderpearl/api/commands/CommandEncoder;Lcom/mojang/renderpearl/api/textures/GpuTextureView;)Lcom/mojang/renderpearl/api/commands/RenderPass;",
            |code| {
                code.aload(1).aload(0).aload(2);
                // Nothing at all, so that the game shows through.
                code.new_("org/joml/Vector4f").dup();
                code.fconst(0.0).fconst(0.0).fconst(0.0).fconst(0.0);
                code.invokespecial("org/joml/Vector4f", "<init>", "(FFFF)V")
                    .invokestatic(
                        "java/util/Optional",
                        "of",
                        "(Ljava/lang/Object;)Ljava/util/Optional;",
                    )
                    .invokeinterface(
                        "com/mojang/renderpearl/api/commands/CommandEncoder",
                        "createRenderPass",
                        "(Ljava/util/function/Supplier;Lcom/mojang/renderpearl/api/textures/GpuTextureView;Ljava/util/Optional;)Lcom/mojang/renderpearl/api/commands/RenderPass;",
                    )
                    .areturn();
            },
        )
        .to_bytes(&Hierarchy::new())
        .map_err(|error| Error::msg(format!("cannot make the GUI's shaders: {error}")))?;
    define_class(
        env,
        jni_str!(jni = patchit::jni, "liquidbounce/ClickGuiShaders"),
        &bytes,
    )
}
