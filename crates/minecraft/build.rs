//! Generates bindings to the game's classes from the official client jar.
//!
//! Minecraft ships without obfuscation since 26.1, so the names in the jar are Mojang's
//! own and no mappings are involved. The jar is taken from `MINECRAFT_JAR`, or downloaded
//! once into `libs/` (ignored by git: it must not be redistributed).

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use patchit_bindgen::Builder;

/// `downloads.client` of 26.3 in Mojang's version manifest.
const VERSION: &str = "26.3";
const CLIENT_SHA1: &str = "e877b6a07acd633fb3bb475002175cec036e7b87";

const CLASSES: &[&str] = &[
    "com.mojang.blaze3d.pipeline.PipelineCache",
    "com.mojang.blaze3d.pipeline.RenderTarget",
    "com.mojang.blaze3d.pipeline.TextureTarget",
    "com.mojang.blaze3d.platform.TextInputManager",
    "com.mojang.blaze3d.platform.Window",
    "com.mojang.blaze3d.platform.cursor.CursorType",
    "com.mojang.blaze3d.platform.cursor.CursorTypes",
    "com.mojang.blaze3d.systems.RenderSystem",
    "com.mojang.blaze3d.systems.SamplerCache",
    "com.mojang.blaze3d.vertex.PoseStack",
    "com.mojang.renderpearl.api.GpuFormat",
    "com.mojang.renderpearl.api.buffers.GpuBufferSlice",
    "com.mojang.renderpearl.api.buffers.TransientMemory",
    "com.mojang.renderpearl.api.commands.CommandEncoder",
    "com.mojang.renderpearl.api.commands.RenderPass",
    "com.mojang.renderpearl.api.device.GpuDevice",
    "com.mojang.renderpearl.api.pipeline.BindGroupLayout",
    "com.mojang.renderpearl.api.pipeline.BindGroupLayout$Builder",
    "com.mojang.renderpearl.api.pipeline.BlendFunction",
    "com.mojang.renderpearl.api.pipeline.ColorTargetState",
    "com.mojang.renderpearl.api.pipeline.CompiledRenderPipeline",
    "com.mojang.renderpearl.api.pipeline.PrimitiveTopology",
    "com.mojang.renderpearl.api.pipeline.RenderPipeline",
    "com.mojang.renderpearl.api.pipeline.RenderPipeline$Builder",
    "com.mojang.renderpearl.api.pipeline.RenderPipeline$Snippet",
    "com.mojang.renderpearl.api.pipeline.ShaderSource",
    "com.mojang.renderpearl.api.pipeline.UniformType",
    "com.mojang.renderpearl.api.textures.FilterMode",
    "com.mojang.renderpearl.api.textures.GpuSampler",
    "com.mojang.renderpearl.api.textures.GpuTexture",
    "com.mojang.renderpearl.api.textures.GpuTextureView",
    "com.mojang.renderpearl.api.vertex.VertexFormat",
    "com.mojang.renderpearl.api.vertex.VertexFormat$Builder",
    "com.mojang.renderpearl.util.UncheckedAutoCloseable",
    "net.minecraft.client.Camera",
    "net.minecraft.client.CameraType",
    "net.minecraft.client.DeltaTracker",
    "net.minecraft.client.DeltaTracker$Timer",
    "net.minecraft.client.KeyMapping",
    "net.minecraft.client.KeyboardHandler",
    "net.minecraft.client.Minecraft",
    "net.minecraft.client.MouseHandler",
    "net.minecraft.client.OptionInstance",
    "net.minecraft.client.Options",
    "net.minecraft.client.gui.Font",
    "net.minecraft.client.gui.Gui",
    "net.minecraft.client.gui.GuiGraphicsExtractor",
    "net.minecraft.client.gui.Hud",
    "net.minecraft.client.gui.Hud$ContextualInfo",
    "net.minecraft.client.gui.components.BossHealthOverlay",
    "net.minecraft.client.gui.components.PlayerFaceExtractor",
    "net.minecraft.client.gui.components.SubtitleOverlay",
    "net.minecraft.client.gui.contextualbar.LocatorBar",
    "net.minecraft.client.gui.screens.LevelLoadingScreen",
    "net.minecraft.client.gui.screens.Overlay",
    "net.minecraft.client.gui.screens.Screen",
    "net.minecraft.client.gui.screens.inventory.AbstractContainerScreen",
    "net.minecraft.client.gui.screens.inventory.ContainerScreen",
    "net.minecraft.client.gui.screens.inventory.InventoryScreen",
    "net.minecraft.client.input.KeyEvent",
    "net.minecraft.client.input.MouseButtonInfo",
    "net.minecraft.client.model.Model",
    "net.minecraft.client.multiplayer.ClientLevel",
    "net.minecraft.client.multiplayer.ClientPacketListener",
    "net.minecraft.client.multiplayer.LevelLoadTracker",
    "net.minecraft.client.multiplayer.MultiPlayerGameMode",
    "net.minecraft.client.multiplayer.PlayerInfo",
    "net.minecraft.client.particle.ParticleEngine",
    "net.minecraft.client.player.AbstractClientPlayer",
    "net.minecraft.client.player.ClientInput",
    "net.minecraft.client.player.KeyboardInput",
    "net.minecraft.client.player.LocalPlayer",
    "net.minecraft.client.renderer.GameRenderer",
    "net.minecraft.client.renderer.LightmapRenderStateExtractor",
    "net.minecraft.client.renderer.MapRenderer",
    "net.minecraft.client.renderer.RenderBuffers",
    "net.minecraft.client.renderer.RenderPipelines",
    "net.minecraft.client.renderer.ScreenEffectRenderer",
    "net.minecraft.client.renderer.SubmitNodeCollection",
    "net.minecraft.client.renderer.SubmitNodeCollector",
    "net.minecraft.client.renderer.SubmitNodeStorage",
    "net.minecraft.client.renderer.WorldBorderRenderer",
    "net.minecraft.client.renderer.blockentity.BeaconRenderer",
    "net.minecraft.client.renderer.blockentity.EnchantTableRenderer",
    "net.minecraft.client.renderer.blockentity.SpawnerRenderer",
    "net.minecraft.client.renderer.entity.EntityRenderDispatcher",
    "net.minecraft.client.renderer.entity.FallingBlockRenderer",
    "net.minecraft.client.renderer.entity.LivingEntityRenderer",
    "net.minecraft.client.renderer.entity.layers.CapeLayer",
    "net.minecraft.client.renderer.entity.layers.CustomHeadLayer",
    "net.minecraft.client.renderer.entity.layers.EquipmentLayerRenderer",
    "net.minecraft.client.renderer.entity.layers.HumanoidArmorLayer",
    "net.minecraft.client.renderer.entity.layers.ItemInHandLayer",
    "net.minecraft.client.renderer.entity.state.ArmedEntityRenderState",
    "net.minecraft.client.renderer.entity.state.AvatarRenderState",
    "net.minecraft.client.renderer.entity.state.EntityRenderState",
    "net.minecraft.client.renderer.entity.state.HumanoidRenderState",
    "net.minecraft.client.renderer.entity.state.LivingEntityRenderState",
    "net.minecraft.client.renderer.feature.FeatureRenderDispatcher",
    "net.minecraft.client.renderer.feature.FeatureRenderDispatcher$PreparedFrame",
    "net.minecraft.client.renderer.fog.FogData",
    "net.minecraft.client.renderer.fog.environment.LavaFogEnvironment",
    "net.minecraft.client.renderer.fog.environment.MobEffectFogEnvironment",
    "net.minecraft.client.renderer.fog.environment.PowderedSnowFogEnvironment",
    "net.minecraft.client.renderer.fog.environment.WaterFogEnvironment",
    "net.minecraft.client.renderer.item.ItemStackRenderState",
    "net.minecraft.client.renderer.item.ItemStackRenderState$FoilType",
    "net.minecraft.client.renderer.rendertype.RenderSetup",
    "net.minecraft.client.renderer.rendertype.RenderType",
    "net.minecraft.client.renderer.state.GameRenderState",
    "net.minecraft.client.renderer.state.level.CameraRenderState",
    "net.minecraft.client.renderer.texture.UvMapping",
    "net.minecraft.client.resources.model.ModelManager",
    "net.minecraft.client.resources.model.geometry.ItemQuads",
    "net.minecraft.client.resources.model.sprite.AtlasManager",
    "net.minecraft.client.resources.model.sprite.SpriteGetter",
    "net.minecraft.client.resources.model.sprite.SpriteId",
    "net.minecraft.core.BlockPos",
    "net.minecraft.core.DefaultedRegistry",
    "net.minecraft.core.Holder",
    "net.minecraft.core.Registry",
    "net.minecraft.core.Vec3i",
    "net.minecraft.core.component.DataComponentHolder",
    "net.minecraft.core.component.DataComponentType",
    "net.minecraft.core.component.DataComponents",
    "net.minecraft.core.particles.ParticleOptions",
    "net.minecraft.core.particles.ParticleTypes",
    "net.minecraft.core.registries.BuiltInRegistries",
    "net.minecraft.network.Connection",
    "net.minecraft.network.chat.Component",
    "net.minecraft.network.chat.ComponentContents",
    "net.minecraft.network.chat.MutableComponent",
    "net.minecraft.network.chat.Style",
    "net.minecraft.network.chat.TextColor",
    "net.minecraft.network.chat.contents.TranslatableContents",
    "net.minecraft.network.chat.numbers.NumberFormat",
    "net.minecraft.network.chat.numbers.StyledFormat",
    "net.minecraft.network.protocol.Packet",
    "net.minecraft.network.protocol.game.ClientboundContainerClosePacket",
    "net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket",
    "net.minecraft.network.protocol.game.ClientboundContainerSetSlotPacket",
    "net.minecraft.network.protocol.game.ClientboundOpenScreenPacket",
    "net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket",
    "net.minecraft.network.protocol.game.ClientboundPlayerRotationPacket",
    "net.minecraft.network.protocol.game.ClientboundSetCursorItemPacket",
    "net.minecraft.network.protocol.game.ClientboundSetHealthPacket",
    "net.minecraft.network.protocol.game.ClientboundSetHeldSlotPacket",
    "net.minecraft.network.protocol.game.ServerboundAcceptTeleportationPacket",
    "net.minecraft.network.protocol.game.ServerboundContainerClickPacket",
    "net.minecraft.network.protocol.game.ServerboundContainerClosePacket",
    "net.minecraft.network.protocol.game.ServerboundInteractPacket",
    "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket",
    "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$Pos",
    "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$PosRot",
    "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$Rot",
    "net.minecraft.network.protocol.game.ServerboundMovePlayerPacket$StatusOnly",
    "net.minecraft.network.protocol.game.ServerboundSetCarriedItemPacket",
    "net.minecraft.network.protocol.game.ServerboundUseItemOnPacket",
    "net.minecraft.network.protocol.game.ServerboundUseItemPacket",
    "net.minecraft.resources.Identifier",
    "net.minecraft.resources.ResourceKey",
    "net.minecraft.util.FormattedCharSequence",
    "net.minecraft.world.Container",
    "net.minecraft.world.InteractionHand",
    "net.minecraft.world.InteractionResult",
    "net.minecraft.world.InteractionResult$Success",
    "net.minecraft.world.InteractionResult$SwingSource",
    "net.minecraft.world.MenuProvider",
    "net.minecraft.world.effect.MobEffect",
    "net.minecraft.world.effect.MobEffectInstance",
    "net.minecraft.world.effect.MobEffects",
    "net.minecraft.world.entity.AgeableMob",
    "net.minecraft.world.entity.Attackable",
    "net.minecraft.world.entity.Entity",
    "net.minecraft.world.entity.EntityFluidInteraction",
    "net.minecraft.world.entity.EntitySelector",
    "net.minecraft.world.entity.EntityType",
    "net.minecraft.world.entity.EquipmentSlot",
    "net.minecraft.world.entity.ExperienceOrb",
    "net.minecraft.world.entity.LivingEntity",
    "net.minecraft.world.entity.MobCategory",
    "net.minecraft.world.entity.MoverType",
    "net.minecraft.world.entity.NeutralMob",
    "net.minecraft.world.entity.ambient.Bat",
    "net.minecraft.world.entity.animal.allay.Allay",
    "net.minecraft.world.entity.animal.fish.WaterAnimal",
    "net.minecraft.world.entity.decoration.ArmorStand",
    "net.minecraft.world.entity.monster.Enemy",
    "net.minecraft.world.entity.player.Input",
    "net.minecraft.world.entity.player.Inventory",
    "net.minecraft.world.entity.player.Player",
    "net.minecraft.world.entity.player.PlayerSkin",
    "net.minecraft.world.entity.projectile.FireworkRocketEntity",
    "net.minecraft.world.entity.projectile.FishingHook",
    "net.minecraft.world.entity.projectile.ProjectileUtil",
    "net.minecraft.world.food.FoodData",
    "net.minecraft.world.inventory.AbstractContainerMenu",
    "net.minecraft.world.inventory.ContainerInput",
    "net.minecraft.world.inventory.InventoryMenu",
    "net.minecraft.world.inventory.Slot",
    "net.minecraft.world.item.Item",
    "net.minecraft.world.item.ItemDisplayContext",
    "net.minecraft.world.item.ItemStack",
    "net.minecraft.world.item.Items",
    "net.minecraft.world.item.component.AttackRange",
    "net.minecraft.world.item.component.SwingAnimation",
    "net.minecraft.world.item.enchantment.Enchantments",
    "net.minecraft.world.item.enchantment.ItemEnchantments",
    "net.minecraft.world.level.BlockGetter",
    "net.minecraft.world.level.ClipContext",
    "net.minecraft.world.level.ClipContext$Block",
    "net.minecraft.world.level.ClipContext$Fluid",
    "net.minecraft.world.level.GameType",
    "net.minecraft.world.level.ItemLike",
    "net.minecraft.world.level.Level",
    "net.minecraft.world.level.LevelHeightAccessor",
    "net.minecraft.world.level.block.Block",
    "net.minecraft.world.level.block.FallingParticlesLeavesBlock",
    "net.minecraft.world.level.block.entity.SignText",
    "net.minecraft.world.level.block.state.BlockBehaviour$BlockStateBase",
    "net.minecraft.world.level.block.state.BlockState",
    "net.minecraft.world.level.border.WorldBorder",
    "net.minecraft.world.level.chunk.ChunkAccess",
    "net.minecraft.world.level.chunk.LevelChunk",
    "net.minecraft.world.level.chunk.LevelChunkSection",
    "net.minecraft.world.level.lighting.SkyLightEngine",
    "net.minecraft.world.phys.AABB",
    "net.minecraft.world.phys.BlockHitResult",
    "net.minecraft.world.phys.EntityHitResult",
    "net.minecraft.world.phys.HitResult",
    "net.minecraft.world.phys.HitResult$Type",
    "net.minecraft.world.phys.Vec2",
    "net.minecraft.world.phys.Vec3",
    "net.minecraft.world.scores.DisplaySlot",
    "net.minecraft.world.scores.Objective",
    "net.minecraft.world.scores.PlayerScoreEntry",
    "net.minecraft.world.scores.PlayerTeam",
    "net.minecraft.world.scores.Scoreboard",
    "net.minecraft.world.scores.Team",
    "net.minecraft.world.scores.TeamColor",
];

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MINECRAFT_JAR");
    let jar = match env::var_os("MINECRAFT_JAR") {
        Some(jar) => PathBuf::from(jar),
        None => download()?,
    };
    // For the tests, which run the game's classes.
    println!("cargo:rustc-env=MINECRAFT_CLIENT_JAR={}", jar.display());
    let mut builder = Builder::new().jar(jar).private_members(true);
    for class in CLASSES {
        builder = builder.allow(*class);
    }
    let bindings = builder.write_to_out_dir("bindings.rs")?;
    if bindings.len() != CLASSES.len() {
        return Err(format!(
            "the jar has {} of the {} classes to bind; is it Minecraft {VERSION}?",
            bindings.len(),
            CLASSES.len()
        )
        .into());
    }
    Ok(())
}

fn download() -> Result<PathBuf, Box<dyn Error>> {
    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("libs");
    let jar = dir.join(format!("minecraft-{VERSION}-client.jar"));
    if jar.exists() {
        return Ok(jar);
    }
    fs::create_dir_all(&dir)?;
    let part = jar.with_extension("part");
    let url = format!("https://piston-data.mojang.com/v1/objects/{CLIENT_SHA1}/client.jar");
    let status = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--output",
        ])
        .arg(&part)
        .arg(&url)
        .status()
        .map_err(|e| format!("cannot run curl ({e}); set MINECRAFT_JAR to the client jar"))?;
    if !status.success() {
        return Err(format!("cannot download {url}; set MINECRAFT_JAR to the client jar").into());
    }
    let sha1 = sha1_smol::Sha1::from(fs::read(&part)?).digest().to_string();
    if sha1 != CLIENT_SHA1 {
        return Err(format!("{url} has SHA-1 {sha1}, expected {CLIENT_SHA1}").into());
    }
    fs::rename(&part, &jar)?;
    Ok(jar)
}
