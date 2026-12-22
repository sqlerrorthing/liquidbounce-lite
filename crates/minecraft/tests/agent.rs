//! Every mixin applies to the classes of the real client jar. Needs Java 25, like the
//! game; skipped without it (set `JAVA_HOME`).

use std::path::{Path, PathBuf};
use std::process::Command;

const TARGETS: &[(&str, usize)] = &[
    ("net.minecraft.client.player.ClientInput", 1),
    ("net.minecraft.client.player.KeyboardInput", 1),
    ("net.minecraft.client.player.LocalPlayer", 5),
    ("net.minecraft.world.entity.LivingEntity", 2),
    ("net.minecraft.world.entity.player.Player", 1),
    ("net.minecraft.world.food.FoodData", 1),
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

/// The agent, which cargo builds into the same directory as the test.
fn agent() -> PathBuf {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    let test = std::env::current_exe().unwrap();
    test.with_file_name(format!("{DLL_PREFIX}minecraft{DLL_SUFFIX}"))
}

#[test]
fn mixins_apply_to_the_game() {
    let Some(java) = java() else {
        eprintln!("skipping: Java 25 not found (set JAVA_HOME)");
        return;
    };
    let out = Command::new(java)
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
    assert!(!stderr.contains("[patchit] error"), "{stderr}");
    for (class, points) in TARGETS {
        let line = format!(
            "patched {} (on load, {points} injection point(s)",
            class.replace('.', "/")
        );
        assert!(stderr.contains(&line), "no `{line}` in\n{stderr}");
    }
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        ["fed true", "hungry false"]
    );
}
