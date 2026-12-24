//! The convenience side of `ModuleManager`: sharing, binds, sequences, tags.

use module::configuration::Config;
use module::events::{Ctx, Event, EventBus, Handler};
use module::{
    Bind, BindAction, Input, InputAction, Module, ModuleCtx, ModuleManager, ModuleToggled, module,
};

#[derive(Event)]
struct Tick;

#[module(category = Movement, bind = Bind::smart(10))]
struct Sprint {}

impl Module for Sprint {}

#[module(category = Render, bind = Bind::hold(11))]
struct Zoom {}

impl Module for Zoom {}

#[module(category = Combat, bind = Bind::mouse(0).with_action(BindAction::Smart))]
struct AutoClicker {}

impl Module for AutoClicker {}

#[derive(Config, Debug, PartialEq, Eq)]
enum Placement {
    Normal,
    Telly,
}

#[module(category = World, disable_on_quit, tag = "placement")]
struct Scaffold {
    placement: Placement,
}

impl Module for Scaffold {}

#[module(category = Combat, listen(Tick))]
struct KillAura {
    #[config(skip)]
    log: Vec<String>,
}

impl Module for KillAura {
    fn on_enabled(&mut self, cx: &mut Ctx<'_, Self>) {
        cx.sequence(|seq| async move {
            loop {
                seq.wait::<Tick>(2).await;
                seq.with(|this, _| this.log.push("swing".into()));
            }
        });
    }
}

impl Handler<Tick> for KillAura {
    fn handle(&mut self, _: &mut Tick, cx: &mut Ctx<'_, Self>) {
        let modules = cx.modules().unwrap();
        if modules.get::<Scaffold>().unwrap().is_running() {
            self.log.push("paused".into());
        }
    }
}

fn press(key: i32) -> Input {
    Input::key(key, InputAction::Press)
}

fn release(key: i32) -> Input {
    Input::key(key, InputAction::Release)
}

#[test]
fn binds() {
    let modules = ModuleManager::with_registered(EventBus::new());
    let sprint = modules.get::<Sprint>().unwrap();
    let zoom = modules.get::<Zoom>().unwrap();

    // Smart, tapped: toggles.
    modules.handle_input(press(10));
    modules.handle_input(release(10));
    assert!(sprint.is_enabled());
    modules.handle_input(press(10));
    modules.handle_input(release(10));
    assert!(!sprint.is_enabled());

    // Smart, held: enabled until the release.
    modules.handle_input(press(10));
    modules.handle_input(Input::key(10, InputAction::Repeat));
    assert!(sprint.is_enabled());
    modules.handle_input(release(10));
    assert!(!sprint.is_enabled());

    // Hold.
    modules.handle_input(press(11));
    assert!(zoom.is_enabled());
    modules.handle_input(release(11));
    assert!(!zoom.is_enabled());

    // A mouse button is not a key with the same code.
    let clicker = modules.get::<AutoClicker>().unwrap();
    modules.handle_input(Input::key(0, InputAction::Press));
    assert!(!clicker.is_enabled());
    modules.handle_input(Input::mouse(0, InputAction::Press));
    modules.handle_input(Input::mouse(0, InputAction::Release));
    assert!(clicker.is_enabled(), "a quick click toggles");

    // Rebinding at runtime.
    zoom.set_bind(Bind::key(12));
    modules.handle_input(press(12));
    assert!(zoom.is_enabled());
}

#[test]
fn shared_manager_and_cross_module_access() {
    let bus = EventBus::new();
    let modules = ModuleManager::with_registered(bus.clone());
    let clone = modules.clone();
    assert_eq!(clone.len(), modules.len());

    let aura = modules.get::<KillAura>().unwrap();
    aura.enable();
    modules.get::<Scaffold>().unwrap().enable();
    bus.emit(&mut Tick);
    bus.emit(&mut Tick);
    assert_eq!(
        modules.with_mut::<KillAura, _>(|a| a.log.clone()).unwrap(),
        ["paused", "paused", "swing"]
    );

    // Disabling drops the sequence along with the other transient hooks.
    aura.disable();
    aura.enable();
    bus.emit(&mut Tick);
    let log = modules.with_mut::<KillAura, _>(|a| a.log.clone()).unwrap();
    assert_eq!(log.iter().filter(|l| *l == "swing").count(), 1);
}

#[test]
fn tags_disconnect_and_unregister() {
    let bus = EventBus::new();
    let modules = ModuleManager::with_registered(bus.clone());
    let scaffold = modules.get::<Scaffold>().unwrap();
    assert_eq!(scaffold.tag().as_deref(), Some("Normal"));
    scaffold.with(|s| s.set("placement", Placement::Telly).unwrap());
    assert_eq!(scaffold.tag().as_deref(), Some("Telly"));

    let toggles = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = toggles.clone();
    let _watcher = bus.register(Watcher(counter));

    scaffold.enable();
    modules.get::<Sprint>().unwrap().enable();
    modules.on_disconnect();
    assert!(!scaffold.is_enabled());
    assert!(modules.get::<Sprint>().unwrap().is_enabled());
    assert_eq!(toggles.load(std::sync::atomic::Ordering::Relaxed), 3);

    let count = modules.len();
    assert!(modules.unregister::<Scaffold>());
    assert!(!modules.unregister::<Scaffold>());
    assert!(modules.get::<Scaffold>().is_none());
    assert!(modules.find("scaffold").is_none());
    assert_eq!(modules.len(), count - 1);
    // Registering again works.
    modules.register(Scaffold::default());
    assert!(modules.find("Scaffold").is_some());
}

struct Watcher(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl module::events::EventListener for Watcher {
    fn subscribe(sub: &mut module::events::Subscriber<'_, Self>) {
        sub.on::<ModuleToggled>(|this, _, _| {
            this.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });
    }
}

#[module(category = Player)]
struct AutoTool {
    #[config(skip)]
    ticks: u32,
}

impl Module for AutoTool {}

#[module::handlers]
impl AutoTool {
    #[on]
    fn tick(&mut self, _: &mut Tick, cx: &mut Ctx<'_, Self>) {
        self.ticks += 1;
        assert!(cx.current_module().is_some());
    }
}

#[test]
fn handler_methods_run_while_enabled() {
    let bus = EventBus::new();
    let modules = ModuleManager::with_registered(bus.clone());
    bus.emit(&mut Tick);
    modules.get::<AutoTool>().unwrap().enable();
    bus.emit(&mut Tick);
    assert_eq!(modules.with_mut::<AutoTool, _>(|t| t.ticks), Some(1));
}

#[module(category = Custom("Scripts"))]
struct ScriptRunner {
    #[config(default = 3)]
    scripts: u32,
}

impl Module for ScriptRunner {}

#[test]
fn custom_categories_guards_and_thread_safety() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<ModuleManager>();
    send_sync::<module::ModuleHandle<ScriptRunner>>();
    send_sync::<EventBus>();

    let modules = ModuleManager::with_registered(EventBus::new());
    let runner = modules.get::<ScriptRunner>().unwrap();
    assert_eq!(runner.info().category, module::Category::Custom("Scripts"));
    assert_eq!(runner.info().category.to_string(), "Scripts");
    assert_eq!(
        modules
            .by_category(module::Category::Custom("Scripts"))
            .count(),
        1
    );

    {
        let mut guard = runner.write().unwrap();
        guard.scripts += 1;
        // This thread holds the module while the guard lives: no deadlock, just `None`.
        assert!(runner.settings().is_none());
    }
    let settings = runner.settings().unwrap();
    assert_eq!(settings.field("scripts").unwrap().get::<u32>(), Some(&4));
}

#[test]
fn readers_do_not_block_each_other_or_events_of_disabled_modules() {
    use std::sync::{Arc, Barrier};

    let bus = EventBus::new();
    let modules = ModuleManager::with_registered(bus.clone());
    let aura = modules.get::<KillAura>().unwrap();
    let held = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));

    let reader = {
        let aura = aura.clone();
        let (held, release) = (held.clone(), release.clone());
        std::thread::spawn(move || {
            let guard = aura.read().unwrap();
            held.wait();
            release.wait();
            guard.log.len()
        })
    };
    held.wait();
    // Another thread reads while the first guard lives.
    assert_eq!(aura.read().unwrap().log.len(), 0);
    assert_eq!(aura.tag(), None);
    // The module is disabled: dispatch checks `running` with shared access and skips it
    // without waiting for the reader.
    bus.emit(&mut Tick);
    release.wait();
    assert_eq!(reader.join().unwrap(), 0);
}
