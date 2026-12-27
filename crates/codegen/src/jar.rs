//! The client jar of the game.
//!
//! Minecraft ships without obfuscation since 26.1, so the names in the jar are Mojang's
//! own and no mappings are involved. The jar is taken from `MINECRAFT_JAR`, or downloaded
//! once into `crates/minecraft/libs/` (ignored by git: it must not be redistributed).

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, process};

use zip::ZipArchive;

use crate::Result;

/// `downloads.client` of 26.3 in Mojang's version manifest.
pub const VERSION: &str = "26.3";
const CLIENT_SHA1: &str = "e877b6a07acd633fb3bb475002175cec036e7b87";

/// The jar, for a build script.
pub fn client_jar() -> Result<PathBuf> {
    println!("cargo:rerun-if-env-changed=MINECRAFT_JAR");
    match env::var_os("MINECRAFT_JAR") {
        Some(jar) => Ok(PathBuf::from(jar)),
        None => download(),
    }
}

/// The names of the files in a directory of `assets/minecraft/`, without `.json`.
pub fn assets(directory: &str) -> Result<BTreeSet<String>> {
    let jar = ZipArchive::new(File::open(client_jar()?)?)?;
    let directory = format!("assets/minecraft/{directory}/");
    let names = jar.file_names().filter_map(|name| {
        let name = name.strip_prefix(&directory)?.strip_suffix(".json")?;
        (!name.contains('/')).then(|| name.to_owned())
    });
    Ok(names.collect())
}

fn download() -> Result<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../minecraft/libs");
    let jar = dir.join(format!("minecraft-{VERSION}-client.jar"));
    if jar.exists() {
        return Ok(jar);
    }
    fs::create_dir_all(&dir)?;
    // Build scripts run at the same time.
    let part = jar.with_extension(format!("{}.part", process::id()));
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
