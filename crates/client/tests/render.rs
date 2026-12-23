//! The modules that show something.

use client::Client;
use client::action::PlayerAction;
use client::event::PlayerUpdateEvent;
use client::modules::client::Targets;
use client::modules::render::chams::{ChamsMode, Image, Mapping, Style};
use client::modules::render::{AntiBlind, Chams, DoRender, FullBright};
use client::target::{EntityStatus, TargetCategory, VisualAllow};
use configuration::{Choice, Color};

const COW: EntityStatus = EntityStatus {
    kind: String::new(),
    category: Some(TargetCategory::Passive),
    own: false,
    own_visible: false,
    living: true,
    alive: true,
    invisible: false,
    sleeping: false,
    attackable: true,
};

fn tick(client: &Client) -> Vec<PlayerAction> {
    client.bus().post(PlayerUpdateEvent::default());
    client.actions().take()
}

#[test]
fn gets_brighter_with_each_tick() {
    let client = Client::new();
    let module = client.modules().get::<FullBright>().unwrap();
    let gamma = |option| module.read().unwrap().gamma(option);
    module.enable();
    assert!((gamma(0.5) - 0.5).abs() < 1e-4);
    tick(&client);
    assert!((gamma(0.5) - 0.6).abs() < 1e-4);
    for _ in 0..200 {
        tick(&client);
    }
    assert!((gamma(0.5) - 15.0).abs() < 1e-4);
    module.disable();
    module.enable();
    assert!((gamma(0.5) - 0.5).abs() < 1e-4);
}

#[test]
fn gives_and_takes_night_vision() {
    let client = Client::new();
    let module = client.modules().get::<FullBright>().unwrap();
    module.with(|it| it.mode.select_name("NightVision"));
    module.enable();
    assert_eq!(tick(&client), [PlayerAction::SetNightVision(true)]);
    module.disable();
    assert_eq!(
        client.actions().take(),
        [PlayerAction::SetNightVision(false)]
    );
}

#[test]
fn hides_what_is_not_selected() {
    let mut module = AntiBlind::default();
    assert!(module.hides(DoRender::PumpkinBlur));
    assert!(!module.hides(DoRender::Title));
    module.do_render.remove(&DoRender::Title);
    assert!(module.hides(DoRender::Title));
}

#[test]
fn shows_targets() {
    let mut targets = Targets::default().visual;
    assert!(!targets.contains(&COW));
    let zombie = EntityStatus {
        category: Some(TargetCategory::Hostile),
        ..COW
    };
    assert!(targets.contains(&zombie));

    targets.entity_types.push("cow".into());
    let cow = EntityStatus {
        kind: "minecraft:cow".into(),
        ..COW
    };
    assert!(targets.contains(&cow));

    let dead = EntityStatus {
        alive: false,
        ..cow.clone()
    };
    assert!(!targets.contains(&dead));
    targets.allow.insert(VisualAllow::Dead);
    assert!(targets.contains(&dead));

    let own = EntityStatus {
        own: true,
        own_visible: true,
        ..cow
    };
    assert!(!targets.contains(&own));
    targets.allow.insert(VisualAllow::Own);
    assert!(targets.contains(&own));
    assert!(!targets.contains(&EntityStatus {
        own_visible: false,
        ..own
    }));
}

#[test]
fn places_pictures() {
    let mut image = Image::default();
    let place = |image: &Image| image.placement((1000, 500), (100, 200));
    assert!(image.repeats());
    assert_eq!(place(&image), [256.0, 512.0, 0.0, 0.0]);

    image.offset.x = 10.0;
    image.mapping.select_name("Stretch");
    assert!(matches!(image.mapping.get(), Mapping::Stretch));
    assert_eq!(place(&image), [1000.0, 500.0, 10.0, 0.0]);

    image.mapping.select_name("Cover");
    assert_eq!(place(&image), [1000.0, 2000.0, 10.0, -750.0]);
    assert!(!image.repeats());
}

#[test]
fn effects_of_styles() {
    let mut chams = Chams::default();
    assert!(matches!(chams.mode.get(), ChamsMode::Normal));
    chams.mode.select_name("Shader");
    let ChamsMode::Shader(shader) = chams.mode.get_mut() else {
        panic!("another mode");
    };
    assert_eq!(shader.color.to_string(), "#4677FFFF");

    // Neon.
    let effect = shader.style.get().effect();
    assert_eq!(effect.params, [1.5, 12.0, 1.2, 0.35, 0.7, 0.5, 0.25, 0.0]);
    assert_eq!(effect.accent, Color::WHITE);
    assert!((effect.range - 24.0).abs() < 1e-4);

    let count = shader.style.get().variants().len();
    assert_eq!(count, 9);
    for index in 0..count {
        shader.style.select(index);
        let range = shader.style.get().effect().range;
        assert!((1.0..=64.0).contains(&range), "{index}: {range}");
    }

    // The bloom would reach farther than the shaders measure.
    shader.style.select_name("Neon");
    if let Style::Neon(neon) = shader.style.get_mut() {
        neon.bloom_radius = 40.0;
    }
    assert!((shader.style.get().effect().range - 64.0).abs() < 1e-4);
}
