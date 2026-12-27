//! Every mixin applies to the classes of the real client jar. Needs Java 25, like the
//! game; skipped without it (set `JAVA_HOME`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGETS: &[(&str, usize)] = &[
    ("net.minecraft.client.Camera", 13),
    ("net.minecraft.client.DeltaTracker$Timer", 3),
    ("net.minecraft.client.KeyboardHandler", 2),
    ("net.minecraft.client.Minecraft", 11),
    ("net.minecraft.client.MouseHandler", 3),
    ("net.minecraft.client.Options", 1),
    ("net.minecraft.client.gui.Hud", 25),
    ("net.minecraft.client.gui.components.BossHealthOverlay", 1),
    ("net.minecraft.client.gui.components.SubtitleOverlay", 5),
    ("net.minecraft.client.gui.screens.Screen", 1),
    ("net.minecraft.client.multiplayer.ClientLevel", 6),
    ("net.minecraft.client.multiplayer.ClientPacketListener", 14),
    ("net.minecraft.client.multiplayer.LevelLoadTracker", 1),
    (
        "net.minecraft.client.multiplayer.LevelLoadTracker$WaitingForPlayerChunk",
        3,
    ),
    ("net.minecraft.client.multiplayer.MultiPlayerGameMode", 6),
    ("net.minecraft.client.particle.ParticleEngine", 1),
    ("net.minecraft.client.player.ClientInput", 1),
    ("net.minecraft.client.player.FirstPersonHandsAndItems", 2),
    ("net.minecraft.client.player.KeyboardInput", 1),
    ("net.minecraft.client.player.LocalPlayer", 27),
    (
        "net.minecraft.client.renderer.FirstPersonHandsAndItemsRenderer",
        3,
    ),
    ("net.minecraft.client.renderer.GameRenderer", 6),
    ("net.minecraft.client.renderer.LevelRenderer", 5),
    (
        "net.minecraft.client.renderer.LightmapRenderStateExtractor",
        2,
    ),
    ("net.minecraft.client.renderer.MapRenderer", 2),
    ("net.minecraft.client.renderer.ScreenEffectRenderer", 2),
    ("net.minecraft.client.renderer.SubmitNodeCollection", 4),
    ("net.minecraft.client.renderer.WorldBorderRenderer", 1),
    (
        "net.minecraft.client.renderer.blockentity.BeaconRenderer",
        1,
    ),
    (
        "net.minecraft.client.renderer.blockentity.EnchantTableRenderer",
        1,
    ),
    (
        "net.minecraft.client.renderer.blockentity.SpawnerRenderer",
        1,
    ),
    (
        "net.minecraft.client.renderer.entity.EntityRenderDispatcher",
        2,
    ),
    (
        "net.minecraft.client.renderer.entity.FallingBlockRenderer",
        2,
    ),
    (
        "net.minecraft.client.renderer.entity.LivingEntityRenderer",
        12,
    ),
    ("net.minecraft.client.renderer.entity.layers.CapeLayer", 1),
    (
        "net.minecraft.client.renderer.entity.layers.CustomHeadLayer",
        1,
    ),
    (
        "net.minecraft.client.renderer.entity.layers.EquipmentLayerRenderer",
        3,
    ),
    (
        "net.minecraft.client.renderer.entity.layers.HumanoidArmorLayer",
        1,
    ),
    (
        "net.minecraft.client.renderer.entity.layers.ItemInHandLayer",
        2,
    ),
    ("net.minecraft.client.renderer.entity.layers.RenderLayer", 2),
    (
        "net.minecraft.client.renderer.entity.player.AvatarRenderer",
        1,
    ),
    (
        "net.minecraft.client.renderer.entity.state.EntityRenderState",
        0,
    ),
    (
        "net.minecraft.client.renderer.fog.environment.LavaFogEnvironment",
        1,
    ),
    (
        "net.minecraft.client.renderer.fog.environment.MobEffectFogEnvironment",
        1,
    ),
    (
        "net.minecraft.client.renderer.fog.environment.PowderedSnowFogEnvironment",
        1,
    ),
    (
        "net.minecraft.client.renderer.fog.environment.WaterFogEnvironment",
        1,
    ),
    ("net.minecraft.network.Connection", 2),
    ("net.minecraft.world.entity.Entity", 1),
    ("net.minecraft.world.entity.EntityFluidInteraction", 1),
    ("net.minecraft.world.entity.LivingEntity", 5),
    ("net.minecraft.world.entity.player.Inventory", 4),
    ("net.minecraft.world.entity.player.Player", 13),
    (
        "net.minecraft.world.entity.projectile.FireworkRocketEntity",
        1,
    ),
    ("net.minecraft.world.entity.projectile.FishingHook", 1),
    ("net.minecraft.world.food.FoodData", 1),
    ("net.minecraft.world.item.Item", 1),
    ("net.minecraft.world.level.Level", 1),
    (
        "net.minecraft.world.level.block.FallingParticlesLeavesBlock",
        1,
    ),
    ("net.minecraft.world.level.block.entity.SignText", 1),
    ("net.minecraft.world.level.lighting.SkyLightEngine", 1),
];

fn java() -> Option<PathBuf> {
    let java = std::env::var_os("JAVA_HOME")
        .map(|home| Path::new(&home).join("bin/java"))
        .unwrap_or_else(|| "java".into());
    let version = Command::new(&java).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&version.stdout).into_owned();
    let major = version.split_whitespace().nth(1)?.split('.').next()?;
    (major.parse::<u32>().ok()? >= 25).then_some(java)
}

/// The library of this package that cargo built for the test: next to it, or, since cargo
/// gives each build unit a directory, in a directory next to the test's.
fn library(name: &str) -> PathBuf {
    let test = std::env::current_exe().unwrap();
    let units = test.ancestors().nth(3).unwrap().read_dir().unwrap();
    units
        .map(|unit| unit.unwrap().path().join("out").join(name))
        .chain([test.with_file_name(name)])
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max()
        .map(|(_, path)| path)
        .unwrap_or_else(|| panic!("no {name} near {}", test.display()))
}

fn agent() -> PathBuf {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    library(&format!("{DLL_PREFIX}minecraft{DLL_SUFFIX}"))
}

#[test]
fn mixins_apply_to_the_game() {
    let Some(java) = java() else {
        eprintln!("skipping: Java 25 not found (set JAVA_HOME)");
        return;
    };
    let game = Path::new(env!("CARGO_TARGET_TMPDIR")).join("game");
    let dump = game.join(".lite-patchit");
    // Left by a previous run of the game.
    let old = dump.join("Old.class");
    fs::create_dir_all(&dump).unwrap();
    fs::write(&old, []).unwrap();
    let out = Command::new(java)
        .current_dir(&game)
        .args(["-Xverify:all", "-Xcheck:jni"])
        .arg(format!(
            "-agentpath:{}=verbose,enable=Sprint",
            agent().display()
        ))
        .args(["-cp", env!("MINECRAFT_CLIENT_JAR")])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/java/LoadTargets.java"
        ))
        .args(TARGETS.iter().map(|(class, _)| class))
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(!stderr.contains("ERROR"), "{stderr}");
    assert!(!old.exists(), "the dump of the previous run is gone");
    for (class, points) in TARGETS {
        let line = format!(
            "patched {} (on load, {points} injection point(s)",
            class.replace('.', "/")
        );
        assert!(stderr.contains(&line), "no `{line}` in\n{stderr}");

        let path = format!("{}.class", class.replace('.', "/"));
        let patched = fs::read(dump.join(&path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(patched.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE]), "{path}");
    }
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        ["fed true", "hungry false"]
    );
}
