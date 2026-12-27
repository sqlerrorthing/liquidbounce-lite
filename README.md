# liquidbounce-lite

[![DLL](https://github.com/sqlerrorthing/liquidbounce-lite/actions/workflows/dll.yml/badge.svg)](https://github.com/sqlerrorthing/liquidbounce-lite/actions/workflows/dll.yml)
![Minecraft 26.3](https://img.shields.io/badge/Minecraft-26.3-62b47a)
![Rust 1.100+](https://img.shields.io/badge/Rust-1.100%2B-dea584?logo=rust&logoColor=white)

<img width="2560" height="1369" alt="javaw_Gd6wtIfYve" src="https://github.com/user-attachments/assets/2e221b2b-ef72-4050-acb6-ba374910edaf" />

[LiquidBounce](https://github.com/CCBlueX/LiquidBounce) for Minecraft, ported to Rust. It is a native library that loads into the game, even one that is already running.

Right Shift opens the menu in a world.

## Running

The first build needs `curl`: it downloads the Minecraft client jar. Set `MINECRAFT_JAR` to use your own copy.

**Into a running game (Windows).** Build the DLL, or take it from the latest [DLL workflow](https://github.com/sqlerrorthing/liquidbounce-lite/actions/workflows/dll.yml) run, and load it into `javaw.exe` with any `LoadLibrary` injector.

```sh
cargo build --release -p inject   # target/release/liquidbounce.dll
```

**When the game starts.** Build the agent and add it to the JVM arguments of the launcher profile.

```sh
cargo build --release -p minecraft
# -agentpath:/path/to/target/release/libminecraft.so   (.dll on Windows, .dylib on macOS)
```
