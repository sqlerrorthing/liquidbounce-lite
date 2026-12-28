//! The value types beyond primitives, and configs as event listeners.

use std::ops::RangeInclusive;

use configuration::events::{Ctx, Event, EventBus};
use configuration::{
    Axis, Color, Config, Curve, Group, Key, Kind, Modes, MultiChoice, Node, NodeValue,
    OrderedChoice, Toggleable, handlers, keys,
};
use serde_json::json;

#[derive(Event)]
struct Tick;

#[derive(Event)]
struct Attack {
    damage: f32,
}

#[derive(Config, Debug, PartialEq, Eq)]
enum Target {
    Players,
    Mobs,
    Animals,
}

#[derive(Config)]
struct Motion {
    #[config(range = 0.0..=10.0, default = 1.0)]
    speed: f32,
    #[config(skip)]
    ticks: u32,
}

#[handlers]
impl Motion {
    #[on]
    fn tick(&mut self, _: &Tick) {
        self.ticks += 1;
    }
}

#[derive(Config)]
struct Vanilla {
    glide: bool,
    #[config(skip)]
    ticks: u32,
}

#[handlers]
impl Vanilla {
    #[on(Tick)]
    fn tick(&mut self) {
        self.ticks += 1;
    }
}

#[derive(Config)]
enum FlyMode {
    Vanilla(Vanilla),
    Motion(Motion),
}

#[derive(Config)]
struct Criticals {
    #[config(range = 1..=5, default = 2)]
    jumps: u8,
    #[config(skip)]
    hits: u32,
}

#[handlers]
impl Criticals {
    #[on(priority = HIGH)]
    fn attack(&mut self, attack: &mut Attack, _cx: &mut Ctx<'_, Self>) {
        attack.damage *= 1.5;
        self.hits += 1;
    }
}

#[derive(Config)]
struct Aura {
    #[config(range = 1..=20, default = 8..=12, suffix = "cps")]
    cps: RangeInclusive<u32>,
    #[config(range = 0.0..=6.0, default = 3.0..=4.2)]
    reach: RangeInclusive<f32>,
    #[config(default = Color::rgb(255, 0, 0))]
    color: Color,
    #[config(not_empty, default = Target::Players.into())]
    targets: MultiChoice<Target>,
    mode: Modes<FlyMode>,
    criticals: Toggleable<Criticals>,
    #[config(skip)]
    attacks: u32,
}

#[handlers]
impl Aura {
    #[on(priority = LOW)]
    fn attack(&mut self, attack: &Attack) {
        assert!(attack.damage > 0.0);
        self.attacks += 1;
    }
}

#[test]
fn ranges_colors_and_multi_choices() {
    let mut aura = Aura::default();
    assert_eq!(aura.cps, 8..=12);

    #[allow(clippy::reversed_empty_ranges)]
    aura.set("cps", 15u32..=3).unwrap();
    assert_eq!(aura.cps, 3..=15, "ends are put in order");
    aura.set("reach", 2.0..=9.0f32).unwrap();
    assert_eq!(aura.reach, 2.0..=6.0, "ends are clamped");

    aura.targets.remove(Target::Players);
    aura.update(json!({ "targets": [] })).unwrap();
    assert_eq!(aura.targets.names(), ["Players"], "not_empty");
    aura.update(json!({ "targets": ["Mobs", "Animals", "Gone"], "color": "#00FF0080" }))
        .unwrap();
    assert_eq!(
        aura.targets.iter().collect::<Vec<_>>(),
        [Target::Mobs, Target::Animals]
    );
    assert_eq!(aura.color, Color::rgba(0, 255, 0, 128));

    let json = serde_json::to_value(&aura).unwrap();
    assert_eq!(json["cps"], json!({ "start": 3, "end": 15 }));
    assert_eq!(json["color"], "#00FF0080");
    assert_eq!(json["targets"], json!(["Mobs", "Animals"]));

    let mut loaded = Aura::default();
    loaded.load_bytes(&aura.to_bytes().unwrap()).unwrap();
    assert_eq!(loaded.cps, 3..=15);
    assert_eq!(loaded.color, aura.color);
    assert_eq!(loaded.targets, aura.targets);

    let schema = aura.export_schema("Aura");
    match &schema.find("cps").unwrap().value {
        NodeValue::IntRange {
            value,
            min,
            max,
            suffix,
            ..
        } => {
            assert_eq!((*value, *min, *max), ([3, 15], Some(1), Some(20)));
            assert_eq!(suffix.as_deref(), Some("cps"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(schema.find("reach").unwrap().value.kind(), Kind::FloatRange);
    assert!(matches!(
        &schema.find("targets").unwrap().value,
        NodeValue::MultiChoice { not_empty: true, choices, .. } if choices.len() == 3
    ));
    let mut imported = Aura::default();
    imported.import_schema(&schema).unwrap();
    assert_eq!(imported.cps, 3..=15);
    assert_eq!(imported.color, aura.color);
    assert_eq!(imported.targets, aura.targets);

    assert!("#ABC".parse::<Color>().unwrap() == Color::rgb(0xAA, 0xBB, 0xCC));
    assert!("nope".parse::<Color>().is_err());
}

#[test]
fn choices_combine_into_sets() {
    let two = Target::Players | Target::Mobs;
    assert!(two.contains(Target::Mobs) && two.contains(two));
    assert!(!two.contains(Target::Mobs | Target::Animals), "all of them");
    assert!(
        two.intersects(Target::Mobs | Target::Animals),
        "any of them"
    );
    assert!(!two.intersects(Target::Animals));

    assert_eq!(two & !Target::Mobs, Target::Players.into());
    assert_eq!(two ^ (Target::Mobs | Target::Animals), !Target::Mobs);
    assert_eq!(two - Target::Players, Target::Mobs.into());
    assert_eq!(!two, Target::Animals.into(), "only options that exist");
    assert_eq!(two | Target::Animals, MultiChoice::all());
}

#[derive(Config)]
struct Spin {
    #[config(
        y = Axis::new("Degrees", -180.0..=180.0).with_step(15.0),
        default = Curve::new([(0.0, 90.0)])
    )]
    curve: Curve,
}

#[test]
fn curves_stay_within_their_axes() {
    let mut spin = Spin::default();
    let points = json!([[1.5, 300.0], [0.0, -45.0], [0.5, 10.0]]);
    spin.update(json!({ "curve": points })).unwrap();
    let normalized = json!({ "curve": [[0.0, -45.0], [0.5, 10.0], [1.0, 180.0]] });
    assert_eq!(serde_json::to_value(&spin).unwrap(), normalized);

    let mut loaded = Spin::default();
    loaded.load_bytes(&spin.to_bytes().unwrap()).unwrap();
    assert_eq!(loaded.curve, spin.curve);

    let schema = spin.export_schema("Spin");
    let NodeValue::Curve { x, y, .. } = &schema.find("curve").unwrap().value else {
        panic!("{schema:?}");
    };
    assert_eq!((x.min, x.max, x.step), (0.0, 1.0, None));
    assert_eq!((y.label.as_str(), y.step), ("Degrees", Some(15.0)));
    assert_eq!((y.min, y.max), (-180.0, 180.0));
    let mut imported = Spin::default();
    imported.import_schema(&schema).unwrap();
    assert_eq!(imported.curve, spin.curve);
}

#[test]
fn modes_keep_every_mode() {
    let mut aura = Aura::default();
    aura.mode.select_name("Motion");
    aura.set("mode.speed", 4.0f32).unwrap();
    aura.mode.select_name("Vanilla");
    aura.set("mode.glide", true).unwrap();

    let json = serde_json::to_value(&aura.mode).unwrap();
    assert_eq!(
        json,
        json!({ "selected": "Vanilla", "Vanilla": { "glide": true }, "Motion": { "speed": 4.0 } })
    );

    // Both modes survive persistence, the selection too.
    let mut loaded = Aura::default();
    loaded.load_bytes(&aura.to_bytes().unwrap()).unwrap();
    assert_eq!(loaded.mode.selected_name(), "Vanilla");
    loaded.mode.select_name("Motion");
    assert_eq!(loaded.get::<f32>("mode.speed"), Some(&4.0));

    // A GUI switching through the Choice interface keeps them as well.
    let mut field = loaded.field_mut("mode").unwrap();
    field.as_choice_mut().unwrap().select_name("Vanilla");
    assert_eq!(loaded.get::<bool>("mode.glide"), Some(&true));

    // A schema names only the selected mode, which selects it.
    let schema = aura.export_schema("Aura");
    let mut imported = Aura::default();
    imported.import_schema(&schema).unwrap();
    assert_eq!(imported.mode.selected_name(), "Vanilla");
    assert_eq!(imported.get::<bool>("mode.glide"), Some(&true));
}

#[test]
fn defaults_are_those_of_the_selected_mode() {
    let mut aura = Aura::default();
    aura.mode.select_name("Motion");
    aura.set("mode.speed", 4.0f32).unwrap();
    let changed = aura.export_schema("Aura");

    let default = aura.default_value("mode.speed").unwrap();
    assert!(
        matches!(default, NodeValue::Float { value: 1.0, .. }),
        "{default:?}"
    );
    let default = aura.default_value("mode").unwrap();
    assert!(matches!(default, NodeValue::Mode { ref value, .. } if value == "Vanilla"));
    assert_eq!(aura.default_value("mode.glide"), None);
    assert_eq!(aura.export_schema("Aura"), changed);
}

#[test]
fn configs_listen_through_handlers_methods() {
    let bus = EventBus::new();
    let aura = bus.register(Aura::default());

    let mut attack = Attack { damage: 2.0 };
    bus.emit(&mut attack);
    assert_eq!(attack.damage, 2.0, "criticals is disabled");
    aura.with(|a, _| a.criticals.enabled = true);
    bus.emit(&mut attack);
    assert_eq!(attack.damage, 3.0, "nested toggleable runs once enabled");
    assert_eq!(
        aura.with(|a, _| (a.attacks, a.criticals.hits)),
        Some((2, 1))
    );

    // Only the selected mode ticks, also after switching through `Modes`.
    bus.emit(&mut Tick);
    aura.with(|a, _| a.mode.select_name("Motion"));
    bus.emit(&mut Tick);
    bus.emit(&mut Tick);
    aura.with(|a, _| a.mode.select_name("Vanilla"));
    bus.emit(&mut Tick);
    let ticks = aura.with(|a, _| {
        let vanilla = match a.mode.get() {
            FlyMode::Vanilla(v) => v.ticks,
            FlyMode::Motion(_) => unreachable!(),
        };
        a.mode.select_name("Motion");
        let motion = match a.mode.get() {
            FlyMode::Motion(m) => m.ticks,
            FlyMode::Vanilla(_) => unreachable!(),
        };
        (vanilla, motion)
    });
    assert_eq!(ticks, Some((2, 2)));
}

#[test]
fn the_items_of_a_list_are_reached_by_their_index() {
    #[derive(Config)]
    struct Label {
        #[config(range = 1..=100, default = 14)]
        size: u32,
    }
    #[derive(Config)]
    struct Labels {
        labels: Vec<Label>,
    }

    let mut labels = Labels {
        labels: vec![Label { size: 1 }, Label { size: 2 }],
    };
    labels.set("labels.1.size", 30_u32).unwrap();
    assert_eq!(labels.get::<u32>("labels.1.size"), Some(&30));
    assert_eq!(labels.get::<u32>("labels.0.size"), Some(&1));
    labels.set("labels.1.size", 101_u32).unwrap();
    assert_eq!(labels.labels[1].size, 100, "the field's limits count");
    assert!(labels.get::<u32>("labels.2.size").is_none());
}

#[derive(Config)]
struct Reach {
    #[config(range = 0.0..=5.0, default = 1.0)]
    increase: f32,
    #[config(range = 0.0..=8.0, on_changed = Self::changed, visible = Self::is_far)]
    walls: f32,
    #[config(skip)]
    changes: u32,
}

impl Reach {
    fn changed(&mut self) {
        self.changes += 1;
    }

    fn is_far(&self) -> bool {
        self.increase > 2.0
    }
}

#[derive(Config)]
struct ScanReach {
    #[config(flatten)]
    reach: Reach,
    #[config(range = 0.0..=7.0, default = 2.0)]
    scan: f32,
    order: OrderedChoice<Target>,
}

#[test]
fn flattened_groups_and_ordered_choices() {
    let mut reach = ScanReach::default();
    reach
        .update(json!({ "increase": 3.0, "walls": 9.0, "scan": 4.0, "order": ["Animals", "Mobs"] }))
        .unwrap();
    assert_eq!((reach.reach.increase, reach.reach.walls), (3.0, 8.0));
    assert_eq!(reach.reach.changes, 1);
    reach.set("walls", 2.0f32).unwrap();
    assert_eq!(reach.reach.changes, 2);

    reach.order.insert(Target::Players);
    reach.order.insert(Target::Mobs);
    let json = serde_json::to_value(&reach).unwrap();
    let order = json!(["Animals", "Mobs", "Players"]);
    assert_eq!(
        json,
        json!({ "increase": 3.0, "walls": 2.0, "scan": 4.0, "order": order })
    );

    let mut loaded = ScanReach::default();
    loaded.load_bytes(&reach.to_bytes().unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&loaded).unwrap(), json);

    let schema = reach.export_schema("Reach");
    assert!(schema.find("walls").unwrap().visible);
    reach.set("increase", 1.0f32).unwrap();
    assert!(!reach.export_schema("Reach").find("walls").unwrap().visible);
}

#[derive(Config, Debug, PartialEq)]
struct Keys {
    #[config(default = Some(Key::keyboard(keys::LEFT_CONTROL)))]
    hold: Option<Key>,
    pick: Option<Key>,
}

#[test]
fn a_key_is_there_or_not() {
    let mut config = Keys::default();
    assert_eq!(
        serde_json::to_value(&config).unwrap(),
        json!({ "hold": "Left Ctrl", "pick": null })
    );
    config
        .update(json!({ "hold": null, "pick": "Mouse 4" }))
        .unwrap();
    assert_eq!((config.hold, config.pick), (None, Some(Key::mouse(4))));

    let node = config.export_schema("Keys");
    let node: Node = serde_json::from_value(serde_json::to_value(node).unwrap()).unwrap();
    let (mut imported, mut loaded) = (Keys::default(), Keys::default());
    imported.import_schema(&node).unwrap();
    loaded.load_bytes(&config.to_bytes().unwrap()).unwrap();
    assert_eq!((&imported, &loaded), (&config, &config));

    assert!(config.update(json!({ "hold": "Ctrl+K" })).is_err());
}

#[test]
fn every_key_has_a_name_of_its_own() {
    for code in 0..300 {
        for key in [Key::keyboard(code), Key::mouse(code)] {
            assert_eq!(key.to_string().parse(), Ok(key));
        }
    }
}
