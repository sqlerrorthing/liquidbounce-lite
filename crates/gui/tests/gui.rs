//! Uses the GUI as the game does: with a mouse, keys and frames.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use configuration::{Color, Config, MultiChoice, Toggleable};
use gui::{CursorStyle, Gui, Look};
use module::events::EventBus;
use module::{
    Bind, BindAction, Input, InputAction, Module, ModuleHandle, ModuleManager, keys, module,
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
    #[config(default = [Target::Players].into_iter().collect())]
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
}

impl Module for Fly {}

/// Shows this.
#[module(category = Render, name = "ClickGUI", bind = Bind::key(keys::RIGHT_SHIFT))]
#[derive(Debug)]
pub struct Own {}

impl Module for Own {}

struct Game {
    gui: Gui,
    modules: ModuleManager,
    own: ModuleHandle<Own>,
    picture: Vec<u8>,
}

impl Game {
    /// With the GUI open.
    fn new() -> Self {
        let modules = ModuleManager::new(EventBus::new());
        modules.register(KillAura::default());
        modules.register(Fly::default());
        let own = modules.register(Own::default());
        own.as_dyn().enable();
        let look = Look::new(1.0, Color::rgb(70, 119, 255));
        let gui = Gui::start(modules.clone(), own.as_dyn(), look).expect("the GUI starts");
        let mut game = Self {
            gui,
            modules,
            own,
            picture: vec![0; (WIDTH * HEIGHT * 4) as usize],
        };
        game.gui.frame(WIDTH, HEIGHT);
        game.gui.open();
        game.until("the GUI shows", |game| game.pixel(700, 100)[3] > 200);
        game.settle();
        game
    }

    fn frame(&mut self) {
        self.gui.frame(WIDTH, HEIGHT);
        let picture = &mut self.picture;
        _ = self.gui.take_updates(|update| {
            if (update.width, update.height) != (WIDTH, HEIGHT) {
                return Ok::<_, ()>(());
            }
            let area = update.area;
            let row = area.width() as usize * 4;
            for (y, pixels) in (area.top..area.bottom).zip(update.pixels.chunks(row)) {
                let start = ((y * WIDTH + area.left) * 4) as usize;
                picture[start..start + row].copy_from_slice(pixels);
            }
            Ok(())
        });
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

    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * WIDTH + x) * 4) as usize;
        self.picture[at..at + 4].try_into().expect("four bytes")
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

    /// With `GUI_SCREENSHOTS` set to a directory, writes the picture there.
    fn screenshot(&self, name: &str) {
        let Some(directory) = std::env::var_os("GUI_SCREENSHOTS") else {
            return;
        };
        let file = std::fs::File::create(Path::new(&directory).join(name)).expect("a new file");
        let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        let straight: Vec<u8> = self
            .picture
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| {
                let alpha = u32::from(pixel[3]).max(1);
                let color = |i: usize| (u32::from(pixel[i]) * 255 / alpha).min(255) as u8;
                [color(0), color(1), color(2), pixel[3]]
            })
            .collect();
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&straight))
            .expect("the picture is written");
    }
}

// Where things are while the GUI is as it was opened: a panel for each category, 232
// pixels wide, side by side in the middle.
const SEARCH: (f64, f64) = (1000.0, 42.0);
const COMBAT: (f64, f64) = (700.0, 105.0);
const KILL_AURA: (f64, f64) = (680.0, 148.0);
const FLY: (f64, f64) = (920.0, 148.0);
const FLY_BIND: (f64, f64) = (985.0, 207.0);
const FLY_BIND_ACTION: (f64, f64) = (1034.0, 207.0);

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
        self.modules.with(f).expect("KillAura is there")
    }

    fn fly_bind(&self) -> Bind {
        self.modules.find("Fly").expect("Fly is there").bind()
    }
}

#[test]
fn it_lies_over_the_game_until_it_is_closed() {
    let mut game = Game::new();
    game.screenshot("modules.png");
    let [red, green, blue, alpha] = game.pixel(5, 5);
    assert_eq!([red, green, blue], [0; 3]);
    assert!((60..120).contains(&alpha), "the game is dimmed: {alpha}");

    game.key(keys::ESCAPE);
    assert!(!game.own.as_dyn().is_enabled());
    game.gui.close();
    game.until("the picture is empty", |game| {
        game.picture.iter().all(|byte| *byte == 0)
    });

    game.gui.open();
    game.until("it shows again", |game| game.pixel(700, 100)[3] > 200);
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
    let is_module = |game: &Game| game.pixel(640, 148)[3] > 200;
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
    game.screenshot("moved.png");
    assert!(!is_module(&game));
    game.left((KILL_AURA.0 - 300.0, KILL_AURA.1 + 200.0));
    assert!(game.is_enabled::<KillAura>());
}

#[test]
fn modules_are_searched() {
    let mut game = Game::new();
    assert!(!game.gui.wants_text());
    game.left(SEARCH);
    assert!(game.gui.wants_text());
    assert_eq!(game.gui.cursor(), CursorStyle::IBeam);
    game.gui.text("fly".into());
    game.settle();
    game.screenshot("search.png");
    game.left(FLY);
    assert!(game.is_enabled::<Fly>());
    assert!(!game.gui.wants_text());

    game.left(SEARCH);
    game.gui
        .button(Input::key(keys::A, InputAction::Press), 0x40);
    game.gui
        .button(Input::key(keys::C, InputAction::Press), 0x40);
    game.settle();
    assert_eq!(game.gui.take_copied().as_deref(), Some("fly"));
}

#[test]
fn a_key_is_bound() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, FLY.0, FLY.1);
    game.left(FLY_BIND);
    assert!(game.gui.is_capturing());
    game.screenshot("bind.png");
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
fn settings_are_changed() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    game.screenshot("settings.png");
    // The end of the range's slider, then an option each of the choices.
    game.left((811.0, 265.0));
    assert!(game.aura(|aura| aura.range) > 5.8);
    game.left((705.0, 382.0));
    assert_eq!(game.aura(|aura| aura.priority), Priority::Health);
    game.left((695.0, 441.0));
    assert!(game.aura(|aura| aura.targets.contains(&Target::Mobs)));
    assert!(game.aura(|aura| aura.targets.contains(&Target::Players)));
    // Its settings fold up with it.
    game.left((803.0, 473.0));
    assert!(!game.aura(|aura| aura.rotations.enabled));

    // Something else changes a setting while the GUI is open.
    game.aura(|aura| aura.range = 1.0);
    game.settle();
    let thumb = game.pixel(621, 265);
    assert!(thumb[0] > 200, "the slider followed: {thumb:?}");
}

#[test]
fn texts_and_colors_are_edited() {
    let mut game = Game::new();
    game.click(keys::MOUSE_RIGHT, KILL_AURA.0, KILL_AURA.1);
    game.left((760.0, 653.0));
    game.key(keys::END);
    game.key(keys::BACKSPACE);
    game.gui.text("!".into());
    game.settle();
    assert_eq!(game.aura(|aura| aura.message.clone()), "Hell!");

    game.left((720.0, 742.0));
    game.gui.text("Alex".into());
    game.settle();
    game.key(keys::ENTER);
    assert_eq!(game.aura(|aura| aura.friends.clone()), ["Steve", "Alex"]);

    game.left((809.0, 594.0));
    game.screenshot("color.png");
}
