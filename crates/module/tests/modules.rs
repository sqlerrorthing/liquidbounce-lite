use std::sync::Arc;

use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};

use module::configuration::{Config, Group, Modes, ToggleHooks, Toggleable};
use module::events::{Ctx, Event, EventBus, EventListener, Handler, Subscriber};
use module::{Bind, Category, Module, ModuleCtx, ModuleManager, ModuleToggled, module};

#[derive(Event)]
struct Tick;

#[derive(Event)]
struct Jump;

#[derive(Config, Debug, PartialEq)]
struct Glide {
    #[config(range = 0.0..=1.0, default = 0.5)]
    fall_speed: f32,
    #[config(skip)]
    ticks: u32,
}

#[derive(Config)]
#[config(listen(Tick))]
struct Vanilla {
    #[config(skip)]
    ticks: u32,
}

impl Handler<Tick> for Vanilla {
    fn handle(&mut self, _: &mut Tick, _: &mut Ctx<'_, Self>) {
        self.ticks += 1;
    }
}

#[derive(Config)]
enum FlyMode {
    Vanilla(Vanilla),
    Glide(Glide),
}

/// Flies, and stops after jumping.
#[module(category = Movement, listen(Jump), aliases("Flight"), bind = Bind::key(70))]
struct Fly {
    mode: FlyMode,
    #[config(range = 0.1..=5.0, default = 1.0)]
    speed: f32,
    #[config(skip)]
    log: Vec<&'static str>,
}

impl Module for Fly {
    fn on_registered(&mut self, _: &mut Ctx<'_, Self>) {
        self.log.push("registered");
    }

    fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
        self.log.push("enabled");
        cx.on::<Tick>(|this, _, _| this.log.push("transient tick"));
    }

    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.log.push("disabled");
    }

    fn tag(&self) -> Option<String> {
        Some(format!("{:.1}", self.speed))
    }
}

impl Handler<Jump> for Fly {
    fn handle(&mut self, _: &mut Jump, cx: &mut Ctx<'_, Self>) {
        self.log.push("jump");
        // Disabling yourself from your own handler is applied right after it returns.
        cx.module::<Fly>().unwrap().disable();
    }
}

#[module(category = Render, enabled, hidden, name = "HUD")]
struct Hud {
    overlay: Toggleable<Glide>,
}

impl Module for Hud {}

#[module(category = Misc, not_activatable)]
struct Settings {
    #[config(name = "Prefix", default = ".".into())]
    prefix: String,
}

impl Module for Settings {}

#[test]
fn registration_metadata_and_lookup() {
    let manager = ModuleManager::with_registered(EventBus::new());
    let names: Vec<_> = manager.iter().map(|m| m.name()).collect();
    assert_eq!(names, ["Fly", "HUD", "Settings"]);

    let fly = manager.find("flight").unwrap();
    assert_eq!(fly.info().category, Category::Movement);
    assert_eq!(
        fly.info().description,
        Some("Flies, and stops after jumping.")
    );
    assert_eq!(fly.bind(), Bind::key(70));
    assert!(!fly.is_enabled());

    let hud = manager.find("hud").unwrap();
    assert!(hud.is_enabled() && hud.is_hidden());

    let settings = manager.find("settings").unwrap();
    settings.enable();
    assert!(!settings.is_enabled(), "not activatable");
    assert_eq!(manager.by_category(Category::Render).count(), 1);
}

#[test]
fn lifecycle_handlers_and_modes() {
    let bus = EventBus::new();
    let toggles = Arc::new(AtomicU32::new(0));
    struct Watcher(Arc<AtomicU32>);
    impl EventListener for Watcher {
        fn subscribe(sub: &mut Subscriber<'_, Self>) {
            sub.on::<ModuleToggled>(|this, e, _| {
                if e.name == "Fly" {
                    this.0.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
    }
    let _watcher = bus.register(Watcher(toggles.clone()));

    let manager = ModuleManager::with_registered(bus.clone());
    let fly = manager.get::<Fly>().unwrap();
    assert_eq!(fly.tag().as_deref(), Some("1.0"));

    bus.emit(&mut Tick); // disabled: nothing runs
    fly.enable();
    bus.emit(&mut Tick);
    bus.emit(&mut Jump); // disables itself
    assert!(!fly.is_enabled());
    bus.emit(&mut Tick);
    fly.enable();
    bus.emit(&mut Tick);

    let (log, ticks) = fly
        .with(|fly| {
            let FlyMode::Vanilla(v) = &fly.mode else {
                panic!()
            };
            (fly.log.clone(), v.ticks)
        })
        .unwrap();
    assert_eq!(
        log,
        [
            "registered",
            "enabled",
            "transient tick",
            "jump",
            "disabled",
            "enabled",
            "transient tick"
        ],
        "the transient hook of the first enable is gone"
    );
    assert_eq!(
        ticks, 2,
        "the mode's handler runs only while the module is enabled"
    );
    assert_eq!(toggles.load(Ordering::SeqCst), 3);
}

#[test]
fn running_modules_can_be_asked() {
    let manager = ModuleManager::with_registered(EventBus::new());
    let is_slow = |fly: &Fly| fly.speed <= 1.0;
    assert!(!manager.is_running_and(is_slow), "disabled");
    let fly = manager.get::<Fly>().unwrap();
    fly.enable();
    assert!(manager.is_running_and(is_slow));
    fly.write().unwrap().speed = 2.0;
    assert!(!manager.is_running_and(is_slow));

    let empty = ModuleManager::new(EventBus::new());
    assert!(!empty.is_running_and(is_slow), "not registered");
}

#[test]
fn gui_settings_and_persistence() {
    let manager = ModuleManager::with_registered(EventBus::new());
    let fly = manager.get::<Fly>().unwrap();
    {
        let mut settings = fly.settings_mut().unwrap();
        settings.field_mut("speed").unwrap().set(9.0f32).unwrap();
        settings
            .field_mut("mode")
            .unwrap()
            .into_choice()
            .unwrap()
            .select_name("glide");
    }
    assert_eq!(fly.read().unwrap().speed, 5.0);
    fly.enable();
    fly.set_bind(Bind::hold(71));
    let saved = manager.save().unwrap();

    let fresh = ModuleManager::with_registered(EventBus::new());
    fresh.load(&saved).unwrap();
    let fly2 = fresh.get::<Fly>().unwrap();
    assert!(fly2.is_enabled());
    assert_eq!(fly2.bind(), Bind::hold(71));
    assert_eq!(
        fly2.with(|f| (f.speed, matches!(f.mode, FlyMode::Glide(_)))),
        Some((5.0, true))
    );
    assert_eq!(
        fly2.with(|f| f.log.clone()).unwrap(),
        ["registered", "enabled"]
    );
}

#[test]
fn schema_api() {
    let manager = ModuleManager::with_registered(EventBus::new());
    let json = serde_json::to_value(manager.export()).unwrap();
    assert_eq!(json[0]["name"], "Fly");
    assert_eq!(json[0]["type"], "toggle");
    assert_eq!(json[0]["fields"][0]["name"], "bind");
    assert_eq!(json[0]["fields"][2]["name"], "mode");

    let patch = serde_json::json!([
        {"name": "flight", "type": "toggle", "enabled": true, "fields": [
            {"name": "speed", "type": "float", "value": 2.0},
            {"name": "hidden", "type": "bool", "value": true},
        ]},
        {"name": "HUD", "type": "toggle", "enabled": false},
    ]);
    manager
        .import(&serde_json::from_value::<Vec<_>>(patch).unwrap())
        .unwrap();
    let fly = manager.get::<Fly>().unwrap();
    assert!(fly.is_enabled() && fly.is_hidden());
    assert_eq!(fly.with(|f| f.speed), Some(2.0));
    assert!(!manager.get::<Hud>().unwrap().is_enabled());

    let bad = serde_json::json!([{"name": "Nope", "type": "toggle", "enabled": true}]);
    assert!(
        manager
            .import(&serde_json::from_value::<Vec<_>>(bad).unwrap())
            .is_err()
    );
}

#[test]
fn manual_registration_and_unregister() {
    let manager = ModuleManager::new(EventBus::new());
    let fly = manager.register(Fly {
        speed: 3.0,
        ..Fly::default()
    });
    assert_eq!(manager.iter().count(), 1);
    // Registering the same type again returns the existing module.
    manager.register(Fly::default());
    assert_eq!(fly.with(|f| f.speed), Some(3.0));
    fly.enable();
    manager.unregister_all();
    assert!(!fly.is_enabled());
    assert!(!manager.bus().has_hooks::<Jump>());
    let _ = fly.with(|f| f.fields().len());
}

#[test]
fn json_values_and_partial_updates() {
    let manager = ModuleManager::with_registered(EventBus::new());
    let json = manager.serialize(serde_json::value::Serializer).unwrap();
    assert_eq!(
        json["Fly"],
        serde_json::json!({
            "enabled": false,
            "bind": { "device": "Keyboard", "key": 70, "action": "Toggle" },
            "hidden": false,
            "settings": { "mode": { "Vanilla": {} }, "speed": 1.0 },
        })
    );

    manager
        .update(serde_json::json!({
            "Flight": { "enabled": true, "settings": { "speed": 3.0 } },
            "HUD": { "overlay": { "enabled": true } },
        }))
        .unwrap();
    let fly = manager.get::<Fly>().unwrap();
    assert!(fly.is_enabled());
    assert_eq!(fly.with(|f| f.speed), Some(3.0));
    assert_eq!(
        manager.get::<Hud>().unwrap().with(|h| h.overlay.enabled),
        Some(true)
    );

    let error = manager
        .update(serde_json::json!({ "Fly": { "settings": { "speed": "fast" } } }))
        .unwrap_err();
    assert_eq!(error.path, "Fly.settings.speed");
}

/// Logs how it is toggled, and the ticks in between.
#[derive(Config)]
struct Part {
    nested: Toggleable<Nested>,
    #[config(skip)]
    log: Vec<&'static str>,
}

impl ToggleHooks for Part {
    fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
        self.log.push("on");
        cx.on::<Tick>(|this, _, _| this.log.push("tick"));
    }

    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.log.push("off");
    }
}

#[derive(Config)]
struct Nested {
    #[config(skip)]
    changes: Vec<bool>,
}

impl ToggleHooks for Nested {
    fn on_enabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.changes.push(true);
    }

    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.changes.push(false);
    }
}

#[derive(Config)]
struct WithNested {
    nested: Toggleable<Nested>,
}

#[derive(Config)]
enum PartMode {
    Off,
    On(WithNested),
}

// Not a `#[module]`: the other tests count those.
#[derive(Config)]
struct Parts {
    part: Toggleable<Part>,
    mode: Modes<PartMode>,
}

impl module::ModuleMeta for Parts {
    const INFO: module::ModuleInfo = module::ModuleInfo {
        name: "Parts",
        category: Category::Misc,
        description: None,
        aliases: &[],
        enabled: false,
        hidden: false,
        bind: Bind::NONE,
        not_activatable: false,
        disable_on_quit: false,
    };
}

impl Module for Parts {}

#[test]
fn groups_are_told_when_they_are_toggled() {
    let bus = EventBus::new();
    let parts = ModuleManager::new(bus.clone()).register(Parts::default());
    let log = || std::mem::take(&mut parts.write().unwrap().part.log);
    let set = |path: &str, value: bool| {
        parts.settings_mut().unwrap().set(path, value).unwrap();
    };

    set("part.enabled", true);
    assert!(log().is_empty(), "the module is disabled");
    parts.enable();
    bus.emit(&mut Tick);
    parts.disable();
    bus.emit(&mut Tick);
    assert_eq!(log(), ["on", "tick", "off"], "follows the module");

    parts.enable();
    set("part.nested.enabled", true);
    set("part.enabled", false);
    set("part.enabled", false);
    bus.emit(&mut Tick);
    set("part.enabled", true);
    bus.emit(&mut Tick);
    let expected = ["on", "off", "on", "tick"];
    assert_eq!(log(), expected, "hooks added while enabled are gone after");
    let changes = |parts: &Parts| parts.part.nested.changes.clone();
    assert_eq!(changes(&parts.read().unwrap()), [true, false, true]);
}

#[test]
fn groups_in_a_mode_are_told_when_it_is_left() {
    let parts = ModuleManager::new(EventBus::new()).register(Parts::default());
    parts.enable();
    let changes = || match parts.write().unwrap().mode.mode_mut(1) {
        Some(PartMode::On(on)) => std::mem::take(&mut on.nested.changes),
        _ => unreachable!(),
    };
    parts.with(|parts| {
        parts.mode.select_name("On");
        parts.set("mode.nested.enabled", true).unwrap();
    });
    assert_eq!(changes(), [true]);
    parts.write().unwrap().mode.select_name("Off");
    assert_eq!(changes(), [false]);
    parts.write().unwrap().mode.select_name("On");
    assert_eq!(changes(), [true]);
}
