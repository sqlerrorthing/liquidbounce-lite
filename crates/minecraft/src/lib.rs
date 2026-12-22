//! Connects the [`client`] to Minecraft 26.3.
//!
//! * [`net`]: bindings to the game's classes, generated from its jar by `build.rs`.
//! * [`mixins`]: patches of the game that emit the client's events.
//! * The agent that installs them:
//!
//! ```text
//! java -agentpath:libminecraft.so=enable=Sprint ...      # when the game starts
//! jcmd <pid> JVMTI.agent_load libminecraft.so enable=Sprint
//! ```
//!
//! `enable` lists the modules to turn on, separated by `+`. `config` is the path of a JSON
//! file with settings, like `{"Sprint": {"enabled": true, "settings": {"mode":
//! "Omnidirectional"}}}`. patchit's own options (`verbose`, `quiet`) work too.

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

pub mod mixins;
mod player;

use client::Client;
use module::ModuleManager;
use patchit::agent::AgentBuilder;
use patchit::{Error, Result};

fn setup(agent: &mut AgentBuilder) -> Result<()> {
    agent.add_all()?;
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
