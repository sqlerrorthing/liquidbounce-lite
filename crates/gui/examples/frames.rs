//! Measures how long the GUI takes until the game can draw a change, at the size of a 1440p screen.
//! `cargo run --release -p gui --example frames`

use std::time::{Duration, Instant};

use configuration::{Color, Config, MultiChoice, Toggleable};
use gui::{Gui, Instance, Look};
use module::events::EventBus;
use module::{Bind, Input, InputAction, Module, ModuleManager, keys, module};

const WIDTH: u32 = 2560;
const HEIGHT: u32 = 1440;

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

/// Waits for the next frame; `None` if nothing changes. Returns the size of what the game
/// has to send to its GPU, too.
fn frame(gui: &Gui) -> Option<(Duration, usize)> {
    let start = Instant::now();
    gui.frame(WIDTH, HEIGHT);
    while start.elapsed() < Duration::from_millis(100) {
        if let Some(frame) = gui.take_frame() {
            let sprites: usize = frame.uploads.iter().map(|it| it.pixels.len()).sum();
            let size = sprites + frame.instances.len() * size_of::<Instance>();
            return Some((start.elapsed(), size));
        }
        std::thread::yield_now();
    }
    None
}

fn settle(gui: &Gui) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(600) {
        frame(gui);
    }
}

fn measure(name: &str, gui: &Gui, mut step: impl FnMut(u32)) {
    settle(gui);
    let mut times = Vec::new();
    let mut bytes = 0;
    for i in 0..60 {
        step(i);
        if let Some((time, size)) = frame(gui) {
            times.push(time);
            bytes += size;
        }
    }
    times.sort();
    if times.is_empty() {
        println!("{name}: nothing changed");
        return;
    }
    println!(
        "{name}: {} frames, median {:.2?}, worst {:.2?}, {} KB each",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1],
        bytes / times.len() / 1024,
    );
}

fn main() {
    let modules = ModuleManager::new(EventBus::new());
    modules.register(KillAura::default());
    modules.register(Fly::default());
    let own = modules.register(Own::default());
    own.as_dyn().enable();
    let gui = Gui::start(
        modules,
        own.as_dyn(),
        Look::new(1.0, Color::rgb(70, 119, 255)),
    )
    .expect("the GUI starts");
    gui.frame(WIDTH, HEIGHT);
    settle(&gui);
    let start = Instant::now();
    gui.open();
    frame(&gui);
    println!("open: {:.2?}", start.elapsed());
    scenarios(&gui);
}

fn scenarios(gui: &Gui) {
    let scale = f64::from(HEIGHT) / 1080.0;
    let at = |x: f64, y: f64| gui.mouse_move(x * scale, y * scale);
    let press = |button| gui.button(Input::mouse(button, InputAction::Press), 0);
    let release = |button| gui.button(Input::mouse(button, InputAction::Release), 0);
    measure("hover", gui, |i| {
        at(if i % 2 == 0 { 700.0 } else { 940.0 }, 148.0);
    });
    at(700.0, 148.0);
    measure("unfold", gui, |i| {
        if i % 20 == 0 {
            press(keys::MOUSE_RIGHT);
            release(keys::MOUSE_RIGHT);
        }
    });
    at(700.0, 105.0);
    press(keys::MOUSE_LEFT);
    measure("drag", gui, |i| {
        at(700.0 + f64::from(i) * 2.0, 105.0 + f64::from(i));
    });
}
