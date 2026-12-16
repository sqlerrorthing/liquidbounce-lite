# liquidbounce-lite

The configuration, event and module APIs of [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), ported to Rust.

| Crate | LiquidBounce counterpart | What it does |
|---|---|---|
| [`events`](crates/events) | `EventManager`, `EventListener`, `handler`/`once`/`until`/`repeated`/`computedOn` | Typed event bus. Listeners are owned by the bus; handlers get `&mut` access to their listener, run by priority, and only while every listener on their path is running. |
| [`configuration`](crates/configuration) | `ValueGroup`, `Value`, `ModeValueGroup`, `ToggleableValueGroup` | `#[derive(Config)]` for structs (groups) and enums (choices, modes). Configs are event listeners, can be walked and edited through `dyn Value`, export/import a serde schema and persist to a compact binary format. |
| [`module`](crates/module) | `ClientModule`, `ModuleManager` | `#[module(...)]` registers a module; `impl Module` overrides `on_enabled`/`on_disabled`/... |
| [`macros`](crates/macros) | | The proc macros behind the three crates. |

Start with the crate docs: `cargo doc --open`.
