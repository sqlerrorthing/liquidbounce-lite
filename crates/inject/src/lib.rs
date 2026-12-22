//! `liquidbounce.dll`: starts the client in a Minecraft 26.3 that is already running.
//!
//! Load it into the game's process with any injector that calls `LoadLibrary`. It needs no
//! parameters and exports nothing to call: `DllMain` starts a thread that finds the
//! process's JVM, registers the modules and patches the game with the mixins of the
//! [`minecraft`](../minecraft/index.html) crate. Classes the game has loaded are patched
//! in place, the others as they load. Modules marked `enabled`, like Sprint, are on.
//!
//! What happened is printed to stderr, which launchers show in the game's log.
//!
//! To load the client as a JVMTI agent (`-agentpath`, `jcmd`), use the `minecraft` library
//! instead: it takes options.
//!
//! Windows only for now; the library is empty elsewhere.

#[cfg(windows)]
mod windows;
