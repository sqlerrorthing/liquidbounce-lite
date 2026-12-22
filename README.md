# liquidbounce-lite

The configuration, event and module APIs of [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), ported to Rust.

| Crate | LiquidBounce counterpart | What it does |
|---|---|---|
| [`events`](crates/events) | `EventManager`, `EventListener`, `handler`/`once`/`until`/`repeated`/`computedOn` | Typed event bus. Listeners are owned by the bus; handlers get `&mut` access to their listener, run by priority, and only while every listener on their path is running. |
| [`configuration`](crates/configuration) | `ValueGroup`, `Value`, `ModeValueGroup`, `ToggleableValueGroup` | `#[derive(Config)]` for structs (groups) and enums (choices, modes). Every value is an event listener gated by its parent. Configs can be walked and edited through `dyn Value`, take per-type options (`range` for numbers, `max_chars` for text), deserialize in place from any serde format (errors carry the path, via `serde_path_to_error`) and persist with [postbag](https://docs.rs/postbag). |
| [`module`](crates/module) | `ClientModule`, `ModuleManager` | `#[module(...)]` registers a module; `impl Module` overrides `on_enabled`/`on_disabled`/... |
| [`macros`](crates/macros) | | The proc macros behind the three crates. |

Start with the crate docs: `cargo doc --open`.
