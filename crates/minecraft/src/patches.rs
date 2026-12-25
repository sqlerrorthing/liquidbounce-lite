//! What patchit reports about its work: the classes it patched and its log.

use std::path::{Path, PathBuf};
use std::{fs, io};

use patchit::agent::{AgentBuilder, ClassDump};
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// Where the patched classes are written, in the game's working directory.
const DUMP_DIRECTORY: &str = ".lite-patchit";

/// Prints patchit's log to stderr: without a subscriber even its errors are lost.
pub fn init_log(agent: &AgentBuilder) {
    let level = if agent.flag("verbose") {
        LevelFilter::DEBUG
    } else if agent.flag("quiet") {
        LevelFilter::ERROR
    } else {
        LevelFilter::INFO
    };
    let log = fmt::layer()
        .with_writer(io::stderr)
        .with_ansi(false)
        .without_time()
        // The GUI's libraries use `tracing` too.
        .with_filter(Targets::new().with_target("patchit", level));
    // It fails if there is a subscriber already, which then gets the log.
    let _ = tracing_subscriber::registry().with(log).try_init();
}

/// Writes every class that gets patched to [`DUMP_DIRECTORY`], in place of those of the
/// previous run. The client works without the dump, so errors are only printed.
pub fn dump_classes(agent: &mut AgentBuilder) {
    // Absolute, because the game may change its working directory later.
    let directory = match empty_directory(Path::new(DUMP_DIRECTORY)) {
        Ok(directory) => directory,
        Err(error) => {
            eprintln!("[liquidbounce] cannot dump classes to {DUMP_DIRECTORY}: {error}");
            return;
        }
    };
    agent.on_class_dump(move |class| {
        if let Err(error) = write_class(class, &directory) {
            eprintln!("[liquidbounce] cannot dump {}: {error}", class.name);
        }
    });
}

fn empty_directory(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    match fs::remove_dir_all(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// Writes the patched class along with the classes patchit made for it, like the bridges
/// that hold the handlers of a class that was already loaded.
fn write_class(class: &ClassDump, directory: &Path) -> io::Result<()> {
    let Some(patched) = &class.patched else {
        return Ok(());
    };
    let made = class.generated.iter().chain(&class.runtime);
    let made = made.map(|class| (&class.name, &class.bytes));
    for (name, bytes) in [(&class.name, patched)].into_iter().chain(made) {
        let path = directory.join(format!("{name}.class"));
        fs::create_dir_all(path.parent().unwrap_or(directory))?;
        fs::write(path, bytes)?;
    }
    Ok(())
}
