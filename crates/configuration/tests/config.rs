use configuration::events::{Ctx, Event, EventBus, Handler, Subscriber};
use configuration::{Config, ErrorKind, Field, Group, Kind, NodeValue, Toggleable, Value, key_of};

#[derive(Event)]
struct Tick;

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
enum Rotations {
    Legit,
    #[config(default)]
    Blatant,
    #[config(name = "None")]
    Off,
}

#[derive(Config, Debug, PartialEq)]
#[config(listen(Tick))]
struct Motion {
    /// Horizontal speed.
    #[config(range = 0.1..=10.0, step = 0.1, default = 1.5, suffix = "b/t")]
    speed: f32,
    #[config(skip)]
    ticks: u32,
}

impl Handler<Tick> for Motion {
    fn handle(&mut self, _: &mut Tick, _: &mut Ctx<'_, Self>) {
        self.ticks += 1;
    }
}

#[derive(Config, Debug, PartialEq)]
#[config(subscribe = Vanilla::hooks)]
struct Vanilla {
    glide: bool,
    #[config(skip)]
    ticks: u32,
}

impl Vanilla {
    fn hooks(sub: &mut Subscriber<'_, Self>) {
        sub.on::<Tick>(|this, _, _| this.ticks += 1);
    }
}

#[derive(Config, Debug, PartialEq)]
enum FlyMode {
    Vanilla(Vanilla),
    Motion(Motion),
    Off,
}

#[derive(Config, Debug, PartialEq, Default)]
#[config(no_default)]
struct Kick {
    #[config(range = 1..=40)]
    interval: u8,
}

#[derive(Config, Debug, PartialEq)]
struct Fly {
    mode: FlyMode,
    rotations: Rotations,
    #[config(range = -5..=20, default = 4)]
    offset: i32,
    #[config(name = "Message")]
    text: String,
    anti_kick: Toggleable<Kick>,
    #[config(range = 0.0..=1.0)]
    chances: Vec<f64>,
}

#[test]
fn defaults_and_metadata() {
    let fly = Fly::default();
    assert!(matches!(
        fly.mode,
        FlyMode::Vanilla(Vanilla { glide: false, .. })
    ));
    assert_eq!(fly.rotations, Rotations::Blatant);
    assert_eq!(fly.offset, 4);

    let names: Vec<_> = fly.fields().iter().map(|f| f.name()).collect();
    assert_eq!(
        names,
        [
            "mode",
            "rotations",
            "offset",
            "Message",
            "anti_kick",
            "chances"
        ]
    );
    let motion = Motion::default();
    let speed = motion.field("speed").unwrap();
    assert_eq!(speed.field().description, Some("Horizontal speed."));
    assert_eq!(speed.field().range, Some((0.1, 10.0)));
    assert_eq!(speed.field().key, key_of("speed"));
    assert_eq!(speed.kind(), Kind::Float);
}

#[test]
fn gui_iteration_downcast_and_set() {
    let mut fly = Fly::default();
    for mut field in fly.fields_mut() {
        match field.kind() {
            Kind::Int => {
                assert_eq!(field.get::<i32>(), Some(&4));
                assert!(field.get::<u32>().is_none());
                assert_eq!(field.set(7u32), Err(7u32), "wrong type is rejected");
                field.set(100i32).unwrap();
            }
            Kind::Choice => {
                let choice = field.as_choice_mut().unwrap();
                assert_eq!(choice.choices(), ["Legit", "Blatant", "None"]);
                assert!(choice.select_name("none"));
            }
            Kind::Text => assert!(field.update::<String>(|s| s.push_str("hi"))),
            _ => {}
        }
    }
    assert_eq!(fly.offset, 20, "clamped to the range");
    assert_eq!(fly.rotations, Rotations::Off);
    assert_eq!(fly.text, "hi");

    let mode = configuration::find_mut(&mut fly, "mode")
        .unwrap()
        .into_choice()
        .unwrap();
    assert_eq!(mode.selected_name(), "Vanilla");
    mode.select(1);
    configuration::find_mut(&mut fly, "mode.speed")
        .unwrap()
        .set(42.0f32)
        .unwrap();
    assert!(matches!(
        fly.mode,
        FlyMode::Motion(Motion { speed: 10.0, .. })
    ));

    configuration::find_mut(&mut fly, "anti_kick.enabled")
        .unwrap()
        .set(true)
        .unwrap();
    configuration::find_mut(&mut fly, "anti_kick.interval")
        .unwrap()
        .set(0u8)
        .unwrap();
    assert_eq!(fly.anti_kick, Toggleable::enabled(Kick { interval: 1 }));

    let mut paths = Vec::new();
    configuration::visit(&fly, &mut |path, _| paths.push(path.to_owned()));
    assert_eq!(
        paths,
        [
            "mode",
            "mode.speed",
            "rotations",
            "offset",
            "Message",
            "anti_kick",
            "anti_kick.enabled",
            "anti_kick.interval",
            "chances",
        ]
    );
}

fn sample() -> Fly {
    Fly {
        mode: FlyMode::Motion(Motion {
            speed: 2.5,
            ticks: 9,
        }),
        rotations: Rotations::Legit,
        offset: -3,
        text: "привет".into(),
        anti_kick: Toggleable::enabled(Kick { interval: 12 }),
        chances: vec![0.25, 0.5],
    }
}

#[test]
fn binary_roundtrip_is_compact() {
    let fly = sample();
    let bytes = fly.to_bytes();
    let mut loaded = Fly::default();
    loaded.load_bytes(&bytes).unwrap();
    // `ticks` is skipped, so it keeps its default.
    assert!(matches!(
        loaded.mode,
        FlyMode::Motion(Motion {
            speed: 2.5,
            ticks: 0
        })
    ));
    assert_eq!(loaded.rotations, Rotations::Legit);
    assert_eq!(loaded.offset, -3);
    assert_eq!(loaded.text, "привет");
    assert_eq!(loaded.anti_kick, fly.anti_kick);
    assert_eq!(loaded.chances, fly.chances);
    // No names or types are stored, only 2-byte keys and lengths:
    // header 5, mode 3+2+7, rotations 3+2, offset 3+1, text 3+12, anti_kick 3+1+4,
    // chances 3+2*(1+8).
    assert_eq!(bytes.len(), 70);
}

#[test]
fn binary_tolerates_schema_changes() {
    // An "old" version of the config: fewer fields, one renamed via `key`, one unknown.
    #[derive(Config)]
    struct Old {
        offset: i32,
        removed_field: String,
        #[config(range = 0..=100)]
        legacy_name: u8,
    }
    #[derive(Config)]
    struct New {
        added: bool,
        offset: i32,
        #[config(key = "legacy_name", name = "Renamed")]
        renamed: u8,
    }
    let old = Old {
        offset: 11,
        removed_field: "gone".into(),
        legacy_name: 77,
    };
    let mut new = New {
        added: true,
        ..New::default()
    };
    new.load_bytes(&old.to_bytes()).unwrap();
    assert!(new.added);
    assert_eq!(new.offset, 11);
    assert_eq!(new.renamed, 77);
}

#[test]
fn binary_errors_are_reported_per_field() {
    let mut fly = Fly::default();
    assert_eq!(
        fly.load_bytes(b"nope").unwrap_err()[0].kind,
        ErrorKind::BadHeader
    );

    // A config where `offset` was a string: the bad field is reported, the rest loads.
    #[derive(Config)]
    struct Wrong {
        offset: String,
        #[config(name = "Message")]
        text: String,
    }
    let wrong = Wrong {
        offset: "x".repeat(12),
        text: "ok".into(),
    };
    let errors = fly.load_bytes(&wrong.to_bytes()).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path, "offset");
    assert_eq!(fly.offset, 4);
    assert_eq!(fly.text, "ok");
}

#[test]
fn schema_export_import_json() {
    let fly = sample();
    let schema = fly.export_schema("Fly");
    let json = serde_json::to_value(&schema).unwrap();
    assert_eq!(json["type"], "group");
    assert_eq!(json["fields"][0]["type"], "mode");
    assert_eq!(json["fields"][0]["value"], "Motion");
    assert_eq!(
        json["fields"][0]["choices"],
        serde_json::json!(["Vanilla", "Motion", "Off"])
    );
    assert_eq!(
        json["fields"][0]["fields"][0]["description"],
        "Horizontal speed."
    );
    assert_eq!(json["fields"][0]["fields"][0]["suffix"], "b/t");
    assert_eq!(json["fields"][2]["min"], -5);
    assert_eq!(json["fields"][4]["type"], "toggle");

    let mut copy = Fly::default();
    copy.import_schema(&serde_json::from_value(json).unwrap())
        .unwrap();
    assert_eq!(copy.to_bytes(), fly.to_bytes());

    // Partial updates from an API: only what changed, metadata optional.
    let patch: configuration::Node = serde_json::from_value(serde_json::json!({
        "name": "Fly", "type": "group", "fields": [
            {"name": "rotations", "type": "choice", "value": "none"},
            {"name": "mode", "type": "mode", "value": "Vanilla", "fields": [
                {"name": "glide", "type": "bool", "value": true}
            ]},
            {"name": "offset", "type": "int", "value": 999},
        ]
    }))
    .unwrap();
    copy.import_schema(&patch).unwrap();
    assert_eq!(copy.rotations, Rotations::Off);
    assert!(matches!(
        copy.mode,
        FlyMode::Vanilla(Vanilla { glide: true, .. })
    ));
    assert_eq!(copy.offset, 20);
    assert_eq!(copy.text, "привет");

    let bad: configuration::Node = serde_json::from_value(serde_json::json!({
        "name": "Fly", "type": "group", "fields": [
            {"name": "offset", "type": "text", "value": "x"},
            {"name": "nope", "type": "bool", "value": true},
        ]
    }))
    .unwrap();
    let errors = copy.import_schema(&bad).unwrap_err();
    assert_eq!(errors.len(), 2, "{errors}");
    assert_eq!(
        schema.find("mode.speed").unwrap().value,
        NodeValue::Float {
            value: 2.5,
            min: Some(0.1),
            max: Some(10.0),
            step: Some(0.1),
            suffix: Some("b/t".into()),
        }
    );
}

#[test]
fn configs_are_listeners() {
    let bus = EventBus::new();
    let fly = bus.register(Fly::default());

    // Vanilla is active: only its hook runs.
    bus.emit(&mut Tick);
    // Switching modes keeps the hooks; now only Motion's `Handler<Tick>` runs.
    fly.with(|fly, _| fly.mode.as_choice_mut().unwrap().select(1));
    bus.emit(&mut Tick);
    bus.emit(&mut Tick);
    fly.with(|fly, _| {
        let FlyMode::Motion(motion) = &fly.mode else {
            panic!()
        };
        assert_eq!(motion.ticks, 2);
    });
    fly.with(|fly, _| fly.mode = FlyMode::Off);
    bus.emit(&mut Tick);
}

#[test]
fn toggleable_gates_hooks() {
    #[derive(Config)]
    struct Outer {
        inner: Toggleable<Vanilla>,
    }
    let bus = EventBus::new();
    let outer = bus.register(Outer::default());
    bus.emit(&mut Tick);
    outer.with(|o, _| o.inner.enabled = true);
    bus.emit(&mut Tick);
    assert_eq!(outer.with(|o, _| o.inner.ticks), Some(1));
}

#[test]
fn manual_value_impl() {
    /// A custom value type: an RGBA color stored as 4 bytes, exported as hex text.
    #[derive(Debug, Default, Clone, Copy, PartialEq)]
    struct Color(u32);

    impl Value for Color {
        fn kind(&self) -> Kind {
            Kind::Text
        }
        fn encode(&self, out: &mut Vec<u8>) {
            out.extend_from_slice(&self.0.to_le_bytes());
        }
        fn decode(&mut self, bytes: &[u8], _: &Field, errors: &mut configuration::Errors) {
            match bytes.try_into() {
                Ok(raw) => self.0 = u32::from_le_bytes(raw),
                Err(_) => errors.push(ErrorKind::UnexpectedEof),
            }
        }
        fn export(&self, _: &Field) -> NodeValue {
            NodeValue::Text {
                value: format!("#{:08x}", self.0),
            }
        }
        fn import(&mut self, value: &NodeValue, _: &Field, errors: &mut configuration::Errors) {
            match value {
                NodeValue::Text { value } => {
                    match u32::from_str_radix(value.trim_start_matches('#'), 16) {
                        Ok(v) => self.0 = v,
                        Err(_) => errors.push(ErrorKind::OutOfRange),
                    }
                }
                other => errors.mismatch(Kind::Text, other),
            }
        }
    }

    #[derive(Config)]
    struct Hud {
        #[config(default = Color(0xff00ff00))]
        color: Color,
    }
    let hud = Hud::default();
    let mut copy = Hud { color: Color(0) };
    copy.load_bytes(&hud.to_bytes()).unwrap();
    assert_eq!(copy.color, Color(0xff00ff00));
    assert_eq!(
        hud.export_schema("Hud").find("color").unwrap().value,
        NodeValue::Text {
            value: "#ff00ff00".into()
        }
    );
}
