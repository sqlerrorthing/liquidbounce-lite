//! Connects the [`client`] to Minecraft 26.3.
//!
//! * [`net`]: bindings to the game's classes, generated from its jar by `build.rs`.
//! * [`mixins`]: patches of the game that emit the client's events.
//! * The agent that installs them:
//!
//! ```text
//! java -agentpath:libminecraft.so ...      # when the game starts
//! jcmd <pid> JVMTI.agent_load libminecraft.so
//! ```
//!
//! To load it into a running game without `jcmd`, see the `inject` crate.
//!
//! Options: `enable` lists the modules to turn on besides those enabled by default,
//! separated by `+`. `config` is the path of a JSON file with settings, like
//! `{"Sprint": {"settings": {"mode": "Omnidirectional"}}}`. `verbose` prints
//! every patched class, `quiet` only errors.
//!
//! The patched classes are written to `.lite-patchit` in the game's working directory.

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

mod actions;
mod anti_blind;
mod auto_blocking;
mod breaking;
mod camera;
mod chams;
mod click_gui;
mod gpu;
mod hud;
mod interaction;
mod inventory;
mod java;
mod keys;
pub mod mixins;
mod packets;
mod patches;
mod player;
mod reach;
mod shapes;
mod simulation;
mod status;
mod target;
mod true_sight;
mod weapon;
mod world;

use client::Client;
use module::ModuleManager;
use packets::GameNetwork;
use patchit::agent::AgentBuilder;
use patchit::{Error, Result};
use world::GameWorld;

/// The game's jar the bindings were generated from; for tests that run its classes.
#[doc(hidden)]
pub const CLIENT_JAR: &str = env!("MINECRAFT_CLIENT_JAR");

/// Registers the modules and the mixins, and applies the agent's options.
pub fn setup(agent: &mut AgentBuilder) -> Result<()> {
    patches::init_log(agent);
    patches::dump_classes(agent);
    agent.add_all()?;
    Client::get().set_world(GameWorld);
    Client::get().set_network(GameNetwork);
    let modules = Client::get().modules();
    if let Some(path) = agent.option("config") {
        load_config(modules, path).map_err(|e| Error::msg(format!("config {path}: {e}")))?;
    }
    for name in agent.option("enable").unwrap_or_default().split('+') {
        if name.is_empty() {
            continue;
        }
        modules
            .find(name)
            .ok_or_else(|| Error::msg(format!("no module named `{name}`")))?
            .enable();
    }
    Ok(())
}

fn load_config(
    modules: &ModuleManager,
    path: &str,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let json = std::fs::read_to_string(path)?;
    modules.update(&mut serde_json::Deserializer::from_str(&json))?;
    Ok(())
}

patchit::agent!(setup = setup);
patchit::library!(setup = setup);
