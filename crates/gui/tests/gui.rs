//! Uses the GUI as the game does: with a mouse, keys and frames.

use std::thread;
use std::time::{Duration, Instant};

use client::hud::{Element, HorizontalAnchor, HudState, Placement, VerticalAnchor};
use client::modules::render::Hud;
use configuration::{Axis, Color, Config, Curve, MultiChoice, Toggleable};
use gui::{CursorStyle, Gui, Instance, Kind, Look};
use module::events::EventBus;
use module::{
    Bind, BindAction, Input, InputAction, Key, Module, ModuleHandle, ModuleManager, keys, module,
};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Distance,
    Health,
    HurtTime,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Players,
    Mobs,
    Animals,
}

#[derive(Config, Debug)]
pub struct Rotations {
    /// How far the view turns in a tick.
    #[config(range = 1.0..=180.0, default = 90.0, suffix = "°")]
    speed: f32,
    smooth: bool,
}

/// Attacks entities around you.
#[module(category = Combat, bind = Bind::key(keys::R))]
#[derive(Debug)]
pub struct KillAura {
    #[config(range = 1.0..=6.0, default = 3.0, suffix = " blocks")]
    range: f32,
    #[config(range = 1..=20, default = 8..=12)]
    cps: std::ops::RangeInclusive<u32>,
    #[config(default = Priority::Distance)]
    priority: Priority,
    #[config(default = Target::Players.into())]
    targets: MultiChoice<Target>,
    #[config(default = Toggleable::enabled(Rotations::default()))]
    rotations: Toggleable<Rotations>,
    #[config(default = Color::rgb(70, 119, 255))]
    color: Color,
    #[config(default = "Hello".to_owned())]
    message: String,
    #[config(default = vec!["Steve".to_owned()])]
    friends: Vec<String>,
}

impl Module for KillAura {}

/// Lets you fly.
#[module(category = Movement)]
#[derive(Debug)]
pub struct Fly {
    #[config(default = 1.0)]
    speed: f32,
    #[config(y = Axis::new("Height", 0.0..=100.0), default = Curve::new([(1.0, 50.0)]))]
    climb: Curve,
    #[config(default = Some(Key::keyboard(keys::LEFT_ALT)))]
    boost: Option<Key>,
}

impl Module for Fly {}

/// What the client itself does.
#[module(category = Client, not_activatable)]
#[derive(Debug)]
pub struct Behavior {
    #[config(default = 100, range = 0..=1000)]
    delay: u32,
    #[config(default = vec!["Alex".to_owned()])]
    friends: Vec<String>,
}

impl Module for Behavior {}

/// Shows this.
#[module(category = Render, name = "ClickGUI", bind = Bind::key(keys::RIGHT_SHIFT))]
#[derive(Debug)]
pub struct Own {}

impl Module for Own {}

struct Game {
    gui: Gui,
    modules: ModuleManager,
    own: ModuleHandle<Own>,
    instances: Vec<Instance>,
}

impl Game {
    /// With the GUI open.
    fn new() -> Self {
        let modules = ModuleManager::new(EventBus::new());
        modules.register(KillAura::default());
        modules.register(Fly::default());
        modules.register(Behavior::default());
        let own = modules.register(Own::default());
        own.as_dyn().enable();
        let look = Look::new(1.0, Color::rgb(70, 119, 255));
        let gui = Gui::start(modules.clone(), own.as_dyn(), look).expect("the GUI starts");
        let mut game = Self {
            gui,
            modules,
            own,
            instances: Vec::new(),
        };
        game.gui.frame(WIDTH, HEIGHT);
        game.gui.open();
        game.until("the GUI shows", |game| game.pixel(700.0, 100.0)[3] > 0.8);
        game.settle();
        game
    }

    fn frame(&mut self) {
        self.gui.frame(WIDTH, HEIGHT);
        if let Some(frame) = self.gui.take_frame() {
            self.instances = frame.instances;
        }
        thread::sleep(Duration::from_millis(4));
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "waited until {what}"
            );
            self.frame();
        }
    }

    /// Lets animations end.
    fn settle(&mut self) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(600) {
            self.frame();
        }
    }

    /// The color of the picture's rectangles at a point, multiplied by the alpha. Text,
    /// shadows and borders are left out.
    fn pixel(&self, x: f32, y: f32) -> [f32; 4] {
        let is_there = |instance: &&Instance| {
            let ([left, top, right, bottom], shape) = (instance.area, instance.shape);
            (Kind::Quad as u8 as f32 - instance.kind[0]).abs() < 0.5
                && (left..right).contains(&x)
                && (top..bottom).contains(&y)
                && (shape[0]..shape[0] + shape[2]).contains(&x)
                && (shape[1]..shape[1] + shape[3]).contains(&y)
        };
        let blend = |below: [f32; 4], instance: &Instance| {
            let [r, g, b, a] = instance.color;
            let above = [r * a, g * a, b * a, a];
            std::array::from_fn(|i| above[i] + below[i] * (1.0 - a))
        };
        self.instances.iter().filter(is_there).fold([0.0; 4], blend)
    }

    fn click(&mut self, button: i32, x: f64, y: f64) {
        self.gui.mouse_move(x, y);
        self.frame();
        self.gui.button(Input::mouse(button, InputAction::Press), 0);
        self.gui
            .button(Input::mouse(button, InputAction::Release), 0);
        self.settle();
    }

    fn key(&mut self, key: i32) {
        self.gui.button(Input::key(key, InputAction::Press), 0);
        self.gui.button(Input::key(key, InputAction::Release), 0);
        self.settle();
    }
}

// Where things are while the GUI is as it was opened: a panel for each category, 232
// pixels wide, side by side in the middle.
const SEARCH: (f64, f64) = (862.0, 42.0);
const SEARCH_FIELD: (f64, f64) = (980.0, 42.0);
const MODULES_TAB: (f64, f64) = (929.0, 42.0);
const CLIENT_TAB: (f64, f64) = (1027.0, 42.0);
/// With a HUD there is a third tab, and more room for them.
const HUD_TAB: (f64, f64) = (1077.0, 42.0);
const ADD_ELEMENT: (f64, f64) = (1200.0, 42.0);
const COMBAT: (f64, f64) = (700.0, 105.0);
const KILL_AURA: (f64, f64) = (680.0, 148.0);
const FLY: (f64, f64) = (920.0, 148.0);
const FLY_BIND: (f64, f64) = (985.0, 184.0);
const FLY_BIND_ACTION: (f64, f64) = (1034.0, 184.0);
/// Below the chart of the climb.
const FLY_BOOST: (f64, f64) = (1020.0, 304.0);

// In the settings of KillAura, while everything is folded up.
const TARGETS: (f64, f64) = (640.0, 405.0);
const ROTATIONS: (f64, f64) = (640.0, 437.0);

impl Game {
    fn left(&mut self, (x, y): (f64, f64)) {
        self.click(keys::MOUSE_LEFT, x, y);
    }

    fn is_enabled<M: Module>(&self) -> bool {
        self.modules
            .get::<M>()
            .is_some_and(|module| module.as_dyn().is_enabled())
    }

    /// Reads KillAura's settings.
    fn aura<R>(&self, f: impl FnOnce(&mut KillAura) -> R) -> R {
        self.modules.with_mut(f).expect("KillAura is there")
    }

    fn fly_bind(&self) -> Bind {
        self.modules.find("Fly").expect("Fly is there").bind()
    }
}

#[test]
fn it_lies_over_the_game_until_it_is_closed() {
    let mut game = Game::new();
    assert!(game.pixel(5.0, 5.0)[3] < 0.01, "the game shows next to it");

    game.key(keys::ESCAPE);
    assert!(!game.own.as_dyn().is_enabled());
    game.gui.close();
    game.until("nothing is drawn", |game| game.instances.is_empty());

    game.gui.open();
    game.until("it shows again", |game| game.pixel(700.0, 100.0)[3] > 0.8);
}

#[test]
fn a_click_toggles_a_module() {
    let mut game = Game::new();
    game.left(FLY);
    assert!(game.is_enabled::<Fly>());
    game.left(FLY);
    assert!(!game.is_enabled::<Fly>());
    game.left(KILL_AURA);
    assert!(game.is_enabled::<KillAura>());

    game.left(KILL_AURA);
    assert!(!game.is_enabled::<KillAura>());
}

#[test]
fn a_category_folds_up_and_moves() {
    let mut game = Game::new();
    let is_module = |game: &Game| game.pixel(640.0, 148.0)[3] > 0.8;
    assert!(is_module(&game));
    game.left(COMBAT);
    assert!(!is_module(&game));
    game.left(COMBAT);
    assert!(is_module(&game));

    // Moving it is not a click.
    game.gui.mouse_move(COMBAT.0, COMBAT.1);
    game.gui
        .button(Input::mouse(keys::MOUSE_LEFT, InputAction::Press), 0);
    game.gui.mouse_move(COMBAT.0 - 300.0, COMBAT.1 + 200.0);
    game.settle();
    game.gui
        .button(Input::mouse(keys::MOUSE_LEFT, InputAction::Release), 0);
    game.settle();
    assert!(!is_module(&game));
    game.left((KILL_AURA.0 - 300.0, KILL_AURA.1 + 200.0));
    assert!(game.is_enabled::<KillAura>());
}

#[test]
fn the_client_has_a_tab() {
    let mut game = Game::new();
    let is_panel = |game: &Game| game.pixel(620.0, 100.0)[3] > 0.8;
    // Between two panels.
    let is_page = |game: &Game| game.pixel(838.0, 100.0)[3] > 0.8;
    // Its category is not next to the other three, which are in the middle.
    assert!(is_panel(&game) && !is_page(&game));

    game.left(CLIENT_TAB);
    assert!(is_page(&game) && !is_panel(&game));
    // Its settings show without a click on it: the end of the slider.
    let delay = |game: &Game| game.modules.with_mut(|it: &mut Behavior| it.delay);
    assert_eq!(delay(&game), Some(100));
    game.left((935.0, 163.0));
    assert!(delay(&game) > Some(900), "{:?}", delay(&game));
    // The panels are really gone.
    game.left(FLY);
    assert!(!game.is_enabled::<Fly>());

    // The search is for the tab that shows.
    game.left(SEARCH);
    game.gui.text("fly".into());
    game.settle();
    assert!(!is_page(&game));
    game.key(keys::ESCAPE);
    game.left(MODULES_TAB);
    game.left(FLY);
    assert!(game.is_enabled::<Fly>());
}

#[test]
fn modules_are_searched() {
    let mut game = Game::new();
    assert!(!game.gui.wants_text());
    game.left(SEARCH);
    assert!(game.gui.wants_text());
    game.gui.mouse_move(SEARCH_FIELD.0, SEARCH_FIELD.1);
    game.settle();
    assert_eq!(game.gui.cursor(), CursorStyle::IBeam);
    game.gui.text("fly".into());
    game.settle();
    game.left(FLY);
    assert!(game.is_enabled::<Fly>());
    assert!(!game.gui.wants_text());

    game.left(SEARCH_FIELD);
    game.gui
        .button(Input::key(keys::A, InputAction::Press), 0x40);
    game.gui
        .button(Input::key(keys::C, InputAction::Press), 0x40);
    game.settle();
    assert_eq!(game.gui.take_copied().as_deref(), Some("fly"));
}

#[test]
fn the_search_opens_with_a_key() {
    let mut game = Game::new();
    // It covers the tab that is chosen.
    let is_field = |game: &Game| game.pixel(890.0, 42.0)[2] < 0.5;
    assert!(!is_field(&game), "it is an icon");
    let ctrl_f = |game: &mut Game| {
        let press = |action| Input::key(keys::F, action);
        game.gui.button(press(InputAction::Press), 0x40);
        game.gui.button(press(InputAction::Release), 0x40);
        game.settle();
    };
    ctrl_f(&mut game);
    assert!(is_field(&game) && game.gui.wants_text());
    game.gui.text("fly".into());
    game.settle();
    game.left(FLY);
    assert!(game.is_enabled::<Fly>());
    assert!(is_field(&game), "it has text");

    // Escape ends the search first, and closes the GUI then.
    game.key(keys::ESCAPE);
    assert!(!is_field(&game));
    // So does the same key, and the cross that the icon has become.
    for _ in 0..2 {
        ctrl_f(&mut game);
        assert!(is_field(&game));
        ctrl_f(&mut game);
        assert!(!is_field(&game) && !game.gui.wants_text());
    }
    game.left(SEARCH);
    assert!(is_field(&game));
    game.gui.text("fly".into());
    game.settle();
    game.left(SEARCH);
    assert!(!is_field(&game) && !game.gui.wants_text());
    assert!(game.own.as_dyn().is_enabled());
    game.key(keys::ESCAPE);
    assert!(!game.own.as_dyn().is_enabled());
}

#[test]
fn text_is_selected() {
    /// How wide the accent color is painted in the search field.
    fn selected(game: &Game) -> f32 {
        let is_selection = |instance: &&Instance| {
            let ([left, top, right, bottom], [r, g, b, a]) = (instance.area, instance.color);
            let accent = [70.0 / 255.0, 119.0 / 255.0, 1.0];
            let is_accent = [r, g, b]
                .iter()
                .zip(accent)
                .all(|(is, accent)| (is - accent).abs() < 0.01);
            let is_path = (instance.kind[0] - Kind::Path as u8 as f32).abs() < 0.5;
            is_path
                && is_accent
                && a > 0.3
                && left > 885.0
                && right - left > 4.0
                && top > 20.0
                && bottom < 64.0
        };
        let widths = game.instances.iter().filter(is_selection);
        widths.map(|it| it.area[2] - it.area[0]).sum()
    }

    let mut game = Game::new();
    game.left(SEARCH);
    game.gui.text("kill aura".into());
    game.settle();
    let width = selected(&game);
    assert!(width < 1.0, "nothing is selected: {width}");

    // With the mouse, from the left end to the right.
    game.gui.mouse_move(891.0, SEARCH.1);
    game.frame();
    let mouse = |action| Input::mouse(keys::MOUSE_LEFT, action);
    game.gui.button(mouse(InputAction::Press), 0);
    game.gui.mouse_move(909.0, SEARCH.1);
    game.settle();
    let part = selected(&game);
    game.gui.mouse_move(1060.0, SEARCH.1);
    game.settle();
    assert!(part > 4.0, "a part is selected: {part}");
    assert!(selected(&game) > part + 20.0, "all of it is selected");
    game.gui.button(mouse(InputAction::Release), 0);
    game.gui
        .button(Input::key(keys::C, InputAction::Press), 0x40);
    game.settle();
    assert_eq!(game.gui.take_copied().as_deref(), Some("kill aura"));

    // With the keys: Shift and an arrow.
    game.key(keys::END);
    let width = selected(&game);
    assert!(width < 1.0, "nothing is selected: {width}");
    for _ in 0..4 {
        game.gui
            .button(Input::key(keys::LEFT, InputAction::Press), 0x01);
    }
    game.settle();
    assert!(selected(&game) > 4.0);
    game.gui
        .button(Input::key(keys::C, InputAction::Press), 0x40);
    game.settle();
    assert_eq!(game.gui.take_copied().as_deref(), Some("aura"));
}

#[test]
fn a_key_is_bound() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, FLY.0, FLY.1);
    game.left(FLY_BIND);
    assert!(game.gui.is_capturing());
    game.key(keys::F);
    assert!(!game.gui.is_capturing());
    assert_eq!(game.fly_bind(), Bind::key(keys::F));

    game.left(FLY_BIND);
    game.click(keys::MOUSE_MIDDLE, 5.0, 5.0);
    assert_eq!(game.fly_bind(), Bind::mouse(keys::MOUSE_MIDDLE));

    game.left(FLY_BIND_ACTION);
    assert_eq!(game.fly_bind().action, BindAction::Hold);

    // A middle click binds without unfolding the settings.
    game.click(keys::MOUSE_MIDDLE, FLY.0, FLY.1);
    assert!(game.gui.is_capturing());
    game.key(keys::G);
    let bind = Bind::key(keys::G).with_action(BindAction::Hold);
    assert_eq!(game.fly_bind(), bind);

    // Escape removes the bind and does not close the GUI.
    game.left(FLY_BIND);
    game.key(keys::ESCAPE);
    assert!(!game.fly_bind().is_bound());
    assert!(game.own.as_dyn().is_enabled());
}

#[test]
fn a_setting_gets_a_key() {
    let mut game = Game::new();
    let boost = |game: &Game| game.modules.with_mut(|fly: &mut Fly| fly.boost);
    game.click(keys::MOUSE_RIGHT, FLY.0, FLY.1);
    // Ctrl is a key, too, and the bind of the module stays.
    game.left(FLY_BOOST);
    assert!(game.gui.is_capturing());
    game.key(keys::LEFT_CONTROL);
    let control = Some(Key::keyboard(keys::LEFT_CONTROL));
    assert_eq!(boost(&game), Some(control));
    assert!(!game.fly_bind().is_bound());

    // A click with the left button changes nothing.
    game.left(FLY_BOOST);
    game.left(FLY_BOOST);
    assert!(!game.gui.is_capturing());
    assert_eq!(boost(&game), Some(control));

    game.left(FLY_BOOST);
    game.key(keys::ESCAPE);
    assert_eq!(boost(&game), Some(None));
    assert!(game.own.as_dyn().is_enabled());
}

#[test]
fn settings_are_changed() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    // The end of the range's slider, then an option each of the choices.
    game.left((808.0, 246.0));
    assert!(game.aura(|aura| aura.range) > 5.8);
    // Its menu drops down, and is gone after a choice.
    let field = (705.0, 368.0);
    let second = (705.0, 368.0 + 14.0 + 4.0 + 5.0 + 26.0 + 13.0);
    game.left(field);
    game.left(second);
    assert_eq!(game.aura(|aura| aura.priority), Priority::Health);
    game.left(field);
    game.key(keys::ESCAPE);
    assert!(game.own.as_dyn().is_enabled(), "only the menu was closed");
    // A second click closes it, too.
    game.left(field);
    game.left(field);
    game.left(TARGETS);
    game.left((695.0, 432.0));
    assert!(game.aura(|aura| aura.targets.contains(Target::Mobs)));
    assert!(game.aura(|aura| aura.targets.contains(Target::Players)));
    game.left((803.0, 464.0));
    assert!(!game.aura(|aura| aura.rotations.enabled));

    // Something else changes a setting while the GUI is open.
    game.aura(|aura| aura.range = 1.0);
    game.settle();
    let thumb = game.pixel(624.0, 246.0);
    assert!(thumb[0] > 0.8, "the slider followed: {thumb:?}");
}

fn watermark(hud: &ModuleHandle<Hud>) -> Element {
    let mut hud = hud.write().unwrap();
    hud.elements.element_mut("watermark").unwrap().clone()
}

#[test]
fn the_hud_is_arranged() {
    let mut game = Game::new();
    let hud = game.modules.register(Hud::default());
    let send = |game: &Game| {
        game.gui.tick_hud(HudState::read(&game.modules));
        game.gui.hud_frame(WIDTH, HEIGHT);
    };
    let placement = || watermark(&hud).placement;
    send(&game);
    game.settle();

    game.left(HUD_TAB);
    assert!(game.gui.is_editing());
    // Here the tabs are further to the left.
    game.left((978.0, 42.0));
    assert!(!game.gui.is_editing());
    game.left(HUD_TAB);
    assert!(game.gui.is_editing());
    send(&game);
    game.settle();

    // By its middle, into the lower right part of the screen.
    let press = |game: &Game, action| game.gui.button(Input::mouse(keys::MOUSE_LEFT, action), 0);
    game.gui.mouse_move(60.0, 33.0);
    press(&game, InputAction::Press);
    game.gui.mouse_move(1500.0, 903.0);
    game.settle();
    press(&game, InputAction::Release);
    game.settle();
    let moved = placement();
    assert_eq!(moved.horizontal, HorizontalAnchor::Right);
    assert_eq!(moved.vertical, VerticalAnchor::Bottom);
    assert_eq!(
        (moved.horizontal_offset % 10, moved.vertical_offset % 10),
        (0, 0)
    );

    // It is still selected.
    send(&game);
    game.key(keys::LEFT);
    let expected = Placement {
        horizontal_offset: moved.horizontal_offset + 1,
        ..moved
    };
    assert_eq!(placement(), expected);
    game.key(keys::DELETE);
    assert!(!watermark(&hud).enabled);

    // One Escape closes the list of elements, the next one leaves the menu.
    game.left(ADD_ELEMENT);
    assert!(game.gui.wants_text());
    game.key(keys::ESCAPE);
    assert!(game.own.as_dyn().is_enabled());
    game.key(keys::ESCAPE);
    assert!(!game.own.as_dyn().is_enabled());
}

#[test]
fn numbers_are_typed() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    // The numbers are to the left of their units, above the sliders.
    let (range, cps) = ((768.0, 216.0), (805.0, 278.0));
    let write = |game: &mut Game, at: (f64, f64), text: &str| {
        game.left(at);
        assert!(game.gui.wants_text(), "a field for {text}");
        game.gui.text(text.into());
        game.settle();
    };
    write(&mut game, range, "4,55");
    game.key(keys::ENTER);
    assert!((game.aura(|aura| aura.range) - 4.55).abs() < 0.001);
    assert!(!game.gui.wants_text());

    // A click elsewhere is enough, and the limits hold.
    write(&mut game, cps, "5-90");
    game.left(SEARCH);
    assert_eq!(game.aura(|aura| aura.cps.clone()), 5..=20);

    // Escape does not close the GUI and leaves the number, and so does nonsense.
    write(&mut game, range, "2");
    game.key(keys::ESCAPE);
    assert!(game.own.as_dyn().is_enabled());
    write(&mut game, range, "far");
    game.key(keys::ENTER);
    assert!((game.aura(|aura| aura.range) - 4.55).abs() < 0.001);
}

#[test]
fn a_group_folds_up() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    // How far down the panel goes. All groups are folded up.
    let bottom = |game: &Game| {
        let mut rows = (200..HEIGHT).step_by(2).map(|y| y as f32);
        rows.find(|y| game.pixel(610.0, *y)[3] < 0.5)
    };
    let folded = bottom(&game).expect("the panel ends");
    let is_enabled = |game: &Game| game.aura(|aura| aura.rotations.enabled);
    // The name, not the switch next to it.
    game.left(ROTATIONS);
    let unfolded = bottom(&game).expect("the panel ends");
    assert!(unfolded > folded + 60.0, "{folded} -> {unfolded}");
    assert!(is_enabled(&game));

    // The switch does not fold it, and it folds while it is off.
    game.left((803.0, ROTATIONS.1));
    assert!(!is_enabled(&game));
    assert_eq!(bottom(&game), Some(unfolded));
    game.left(ROTATIONS);
    assert_eq!(bottom(&game), Some(folded));
    game.left(ROTATIONS);
    assert_eq!(bottom(&game), Some(unfolded));
    assert!(!is_enabled(&game));
    game.left(ROTATIONS);

    // So does a multiple choice.
    game.left(TARGETS);
    assert!(bottom(&game) > Some(folded + 20.0));
    game.left(TARGETS);
    assert_eq!(bottom(&game), Some(folded));
}

#[test]
fn a_curve_is_changed() {
    /// Where a point is in the chart, once that is unfolded.
    fn place(x: f64, y: f64) -> (f64, f64) {
        (172.0f64.mul_add(x, 883.5), 1.28f64.mul_add(-y, 434.0))
    }
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, FLY.0, FLY.1);
    game.left((880.0, 270.0));
    let points = |game: &Game| -> Vec<(f32, f32)> {
        let points = |fly: &mut Fly| fly.climb.points().iter().map(|at| (at.x, at.y)).collect();
        game.modules.with_mut(points).unwrap_or_default()
    };
    let mouse_move = |game: &mut Game, (x, y): (f64, f64)| {
        game.gui.mouse_move(x, y);
        game.settle();
    };
    let button = |game: &mut Game, action| {
        let button = Input::mouse(keys::MOUSE_LEFT, action);
        game.gui.button(button, 0);
        game.settle();
    };
    // The chart also has a point at the start. Looking at it changes nothing.
    mouse_move(&mut game, place(0.0, 50.0));
    assert_eq!(points(&game), [(1.0, 50.0)]);

    mouse_move(&mut game, place(0.25, 80.0));
    button(&mut game, InputAction::Press);
    assert_eq!(points(&game), [(0.0, 50.0), (0.25, 80.0), (1.0, 50.0)]);
    mouse_move(&mut game, place(0.5, 20.0));
    let moved = [(0.0, 50.0), (0.5, 20.0), (1.0, 50.0)];
    assert_eq!(points(&game), moved);
    button(&mut game, InputAction::Release);
    mouse_move(&mut game, place(0.75, 70.0));
    assert_eq!(points(&game), moved, "it has let go of the point");

    // Its numbers are next to it, and can be typed there.
    let (x, y) = place(0.5, 20.0);
    mouse_move(&mut game, (x, y));
    mouse_move(&mut game, (x - 13.0, y + 18.0));
    game.left((x - 13.0, y + 18.0));
    game.gui.text("0.333".into());
    game.key(keys::TAB);
    game.gui.text("66,6".into());
    game.key(keys::ENTER);
    assert_eq!(points(&game), [(0.0, 50.0), (0.333, 66.6), (1.0, 50.0)]);
    // The icon next to the name resets the curve.
    game.left((1047.0, 270.0));
    assert_eq!(points(&game), [(1.0, 50.0)]);

    // The keys are for the chart after a click on it, until it is gone.
    game.left(place(0.5, 20.0));
    game.key(keys::UP);
    assert_eq!(points(&game), [(0.0, 50.0), (0.5, 21.0), (1.0, 50.0)]);
    let (x, y) = place(0.5, 21.0);
    game.click(keys::MOUSE_RIGHT, x, y);
    assert_eq!(points(&game), [(0.0, 50.0), (1.0, 50.0)]);
    game.click(keys::MOUSE_RIGHT, FLY.0, FLY.1);
    game.key(keys::ESCAPE);
    assert!(!game.own.as_dyn().is_enabled(), "it closes the GUI again");
}

#[test]
fn texts_and_colors_are_edited() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    game.left((760.0, 528.0));
    game.key(keys::END);
    game.key(keys::BACKSPACE);
    game.gui.text("!".into());
    game.settle();
    assert_eq!(game.aura(|aura| aura.message.clone()), "Hell!");

    game.left((720.0, 617.0));
    game.gui.text("Alex".into());
    game.settle();
    game.key(keys::ENTER);
    assert_eq!(game.aura(|aura| aura.friends.clone()), ["Steve", "Alex"]);

    game.left((809.0, 469.0));
}
