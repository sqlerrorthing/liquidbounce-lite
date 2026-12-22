# liquidbounce-lite

The configuration, event and module APIs of [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), ported to Rust.

| Crate | LiquidBounce counterpart | What it does |
|---|---|---|
| [`events`](crates/events) | `EventManager`, `EventListener`, `handler`/`once`/`until`/`repeated`/`computedOn`/`after`/`every`/`sequenceHandler` | Typed event bus. Listeners are owned by the bus; handlers get `&mut` access to their listener, run by priority, and only while every listener on their path is running. Sequences are `async` blocks that await events (`seq.wait::<Tick>(5).await`) without a runtime. |
| [`configuration`](crates/configuration) | `ValueGroup`, `Value`, `ModeValueGroup`, `ToggleableValueGroup` | `#[derive(Config)]` for structs (groups) and enums (choices, modes). Every value is an event listener gated by its parent. Configs can be walked and edited through `dyn Value`, take per-type options (`range` for numbers, `max_chars` for text), deserialize in place from any serde format (errors carry the path, via `serde_path_to_error`) and persist with [postbag](https://docs.rs/postbag). Value types cover LiquidBounce's: sliders, int/float ranges, text, colors, choices, multi-choices, modes (`Modes<E>` keeps every mode's settings), toggleable groups, lists and custom types. Fields take `on_changed` and `visible` hooks; `#[on]` methods in a `#[handlers]` impl become the config's event hooks; `config.set("mode.speed", 2.0)` sets by path. |
| [`module`](crates/module) | `ClientModule`, `ModuleManager` | `#[module(...)]` registers a module; `impl Module` overrides `on_enabled`/`on_disabled`/... The manager is a cloneable handle that handlers reach through `cx.modules()`; it handles Toggle/Hold/Smart key and mouse binds, `disable_on_quit`, array-list tags, persistence and the schema API. |
| [`client`](crates/client) | `event.events`, `features.module.modules` | The game's events and the client's modules, without the JVM: modules are tested by posting events. So far: Sprint. |
| [`minecraft`](crates/minecraft) | `injection.mixins` | Minecraft 26.3 bindings generated from its jar with [patchit](https://github.com/sqlerrorthing/patchit), the mixins that emit the events, and the JVMTI agent. |
| [`macros`](crates/macros) | | The proc macros behind the three crates. |

Start with the crate docs: `cargo doc --open`.

## Running it in the game

The first build downloads the official Minecraft 26.3 client jar (41 MB, needs `curl`) to generate the bindings; set `MINECRAFT_JAR` to use your own copy. Minecraft is not obfuscated since 26.1, so no mappings are needed.

```text
cargo build --release -p minecraft
# add to the JVM arguments of the launcher profile (`.so`, `.dll` or `.dylib`):
-agentpath:/path/to/target/release/libminecraft.so=enable=Sprint
```

`config=/path/to/config.json` instead of `enable=...` also changes settings, for example `{"Sprint": {"enabled": true, "settings": {"mode": "Omnidirectional", "ignore": ["Hunger"]}}}`.
