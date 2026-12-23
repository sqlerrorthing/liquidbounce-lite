# liquidbounce-lite

The configuration, event and module APIs of [LiquidBounce](https://github.com/CCBlueX/LiquidBounce), ported to Rust.

| Crate | LiquidBounce counterpart | What it does |
|---|---|---|
| [`events`](crates/events) | `EventManager`, `EventListener`, `handler`/`once`/`until`/`repeated`/`computedOn`/`after`/`every`/`sequenceHandler` | Typed event bus. Listeners are owned by the bus; handlers get `&mut` access to their listener, run by priority, and only while every listener on their path is running. Sequences are `async` blocks that await events (`seq.wait::<Tick>(5).await`) without a runtime. |
| [`configuration`](crates/configuration) | `ValueGroup`, `Value`, `ModeValueGroup`, `ToggleableValueGroup` | `#[derive(Config)]` for structs (groups) and enums (choices, modes). Every value is an event listener gated by its parent. Configs can be walked and edited through `dyn Value`, take per-type options (`range` for numbers, `max_chars` for text), deserialize in place from any serde format (errors carry the path, via `serde_path_to_error`) and persist with [postbag](https://docs.rs/postbag). Value types cover LiquidBounce's: sliders, int/float ranges, text, colors, choices, multi-choices, modes (`Modes<E>` keeps every mode's settings), toggleable groups, lists and custom types. Fields take `on_changed` and `visible` hooks; `#[on]` methods in a `#[handlers]` impl become the config's event hooks; `config.set("mode.speed", 2.0)` sets by path. |
| [`module`](crates/module) | `ClientModule`, `ModuleManager` | `#[module(...)]` registers a module; `impl Module` overrides `on_enabled`/`on_disabled`/... The manager is a cloneable handle that handlers reach through `cx.modules()`; it handles Toggle/Hold/Smart key and mouse binds, `disable_on_quit`, array-list tags, persistence and the schema API. |
| [`client`](crates/client) | `event.events`, `features.module.modules` | The game's events and the client's modules, without the JVM: modules are tested by posting events. So far: KillAura, AutoWeapon, Sprint, NoJumpDelay, NoPush, FastExp, FastUse, NoRotateSet, NoSlotSet, Reach, AutoTool, Timer, FreeCam, Rotations, AntiBlind, Chams, FullBright, Targets, Inventory, HUD and ClickGUI. `client::rotation` is LiquidBounce's `RotationManager`: modules ask for a rotation with a priority (`cx.rotate(target, RequestPriority::NORMAL)`) and take its settings from a `RotationConfig` field. In the same way they ask for a hotbar slot the player does not see (`SilentHotbar`), another game speed (`Timer`), a pause in combat (`CombatManager`), or that the player does something (`cx.act(PlayerAction::ReleaseItem)`). `client::hud` has the elements of the HUD with their settings and places, and `Notifications` for what modules tell the user. `client::inventory` is LiquidBounce's `InventoryManager`: it asks modules for clicks in the inventory with an `InventoryPlanEvent` and performs them with their delays, one chain at a time. `cx.world()` answers what modules ask about the world while they decide, and they draw into it by adding shapes to a `WorldRenderEvent`, or below the HUD with an `OverlayRenderEvent`. |
| [`gui`](crates/gui) | `src-theme` | The menu behind ClickGUI and the HUD with its editor, built with [GPUI](https://www.gpui.rs) and gpui-component (the libraries of [gpui-kit](https://crates.io/crates/gpui-kit)). It has no window: GPUI runs on a thread of its own with a platform made for the game, and the game draws the result on its GPU, with OpenGL or Vulkan. Modules and settings come from the schema API, so new ones appear by themselves. |
| [`minecraft`](crates/minecraft) | `injection.mixins` | Minecraft 26.3 bindings generated from its jar with [patchit](https://github.com/sqlerrorthing/patchit), the mixins that emit the events, and the JVMTI agent. |
| [`inject`](crates/inject) | | `liquidbounce.dll` for Windows: starts the client in the running game it is loaded into. |
| [`macros`](crates/macros) | | The proc macros behind the three crates. |

Start with the crate docs: `cargo doc --open`.

## Running it in the game

Right Shift opens ClickGUI in a world. Each category is a panel: click its title to fold it, drag it to move it. Click a module to toggle it, right-click it for its settings (a click on the name of a group or of a multiple choice unfolds it), middle-click it to bind a key. Next to the key, a click switches between Toggle, Hold and Smart. Ctrl+F or the icon at the top searches, and leaves the search again. The tab `Client` has the settings of the client itself, which are the modules of the category `Client`. Escape or Right Shift closes the menu.

The button next to the search opens the editor of the HUD. Drag an element to move it: it belongs to the corner, edge or middle of the screen that is closest, and sticks to a grid, to the middle and to other elements, unless Shift is held. Click an element for its settings, and to reset or remove it; the arrow keys move it by a pixel, and Delete removes it. "Add element" has the others, texts and pictures among them. An element that shows what the game shows too, like the scoreboard, the effects or the hotbar, takes its place.

Chams shows entities through walls: as they are, with a picture of your own (`file` is the path of a PNG or JPEG), or with one of nine effects. Which entities count is set in Targets, for all modules, or in `custom_targets`, for Chams only. By default that is players and hostile mobs, but not animals.

FreeCam takes the camera out of your body: the movement keys fly it, jump and sneak move it up and down. Clicks interact with what the camera looks at, also behind walls, within the reach the server allows from your body.

FastUse sends several movement packets in a tick. Servers of 26.3 do not count them as time any more, and disconnect players that send more than one position in a tick, which the packet types Full and PositionAndOnGround do. The Crossbow mode sends none.

KillAura fights the enemies around you. It turns to them for the server only, so your camera stays where it is. Who counts as an enemy is set in Targets, for all modules, or in `custom_targets`, for KillAura only. Two settings of its clicker may surprise you: with `miss_cooldown` it does not hit while a screen of the game, like the inventory, is open, and with `ignore_when_exiting_range` FailSwing swings in every tick.

AutoWeapon hits with the best weapon of your hotbar: a sword, unless `preferred` says something else, an axe against a shield, and a mace when you fall far enough for its smash attack. Your own slot stays selected on the screen. `change_on` changes the weapon just before a hit, or already when KillAura has a target. With `Attack`, the cooldown the game shows is the one of that weapon, but the server still counts the first hit after a change with the damage of the item you held before; `Target` avoids that. A weapon that takes longer from one hit to the next than `switch_back` is put away in between, which starts its cooldown again: raise `switch_back` for slow axes and maces.

Timer changes how fast the game runs. Its Boost mode is fast while you move and saves up the time for that while you stand, so the game never runs ahead of the server further than `balance` allows.

Building needs Rust 1.100 or newer.

The first build downloads the official Minecraft 26.3 client jar (41 MB, needs `curl`) to generate the bindings; set `MINECRAFT_JAR` to use your own copy. Minecraft is not obfuscated since 26.1, so no mappings are needed.

### Into a running game (Windows)

```text
cargo build --release -p inject
```

Every push to `main` also builds the DLL on GitHub: it is the `liquidbounce-dll` artifact of the [DLL workflow](https://github.com/sqlerrorthing/liquidbounce-lite/actions/workflows/dll.yml), kept for 3 days.

Load `target/release/liquidbounce.dll` into the game's process (`javaw.exe`) with any `LoadLibrary` injector. It takes no parameters: it finds the JVM, registers the modules and patches the game's classes, loaded or not. Sprint is enabled by default. The result is printed to stderr with a `[liquidbounce]` prefix, which the launcher shows in the game's log.

### When the game starts

```text
cargo build --release -p minecraft
# add to the JVM arguments of the launcher profile (`.so`, `.dll` or `.dylib`):
-agentpath:/path/to/target/release/libminecraft.so
```

`cargo rustc --release -p minecraft --crate-type cdylib` makes a much smaller library, but takes longer: Cargo optimizes across crates only when it builds nothing else.

Options follow the path after `=`: `enable=A+B` turns on more modules, `config=/path/to/config.json` also changes settings, for example `{"Sprint": {"settings": {"mode": "Omnidirectional", "ignore": ["Hunger"]}}}`.
