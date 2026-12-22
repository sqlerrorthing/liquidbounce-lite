use configuration::events::{Ctx, Event, EventBus, Handler, Subscriber};
use configuration::{
    Choice, Config, Field, Group, Kind, NodeValue, NumberOptions, SetError, SetErrorReason,
    Setting, TextOptions, Toggleable, Value,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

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

#[derive(Config, Debug, PartialEq)]
struct Kick {
    #[config(range = 1..=40, default = 10)]
    interval: u8,
}

#[derive(Config, Debug, PartialEq)]
struct Fly {
    mode: FlyMode,
    rotations: Rotations,
    #[config(range = -5..=20, default = 4)]
    offset: i32,
    #[config(name = "Message", max_chars = 8)]
    text: String,
    anti_kick: Toggleable<Kick>,
    #[config(range = 0.0..=1.0)]
    chances: Vec<f64>,
}

#[test]
fn defaults_and_options() {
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

    // Options are defined by the value type: numbers get a range, text a length limit,
    // a bool nothing at all.
    let motion = Motion::default();
    let speed = motion.field("speed").unwrap();
    assert_eq!(speed.field().description, Some("Horizontal speed."));
    let options = speed.options::<NumberOptions<f32>>().unwrap();
    assert_eq!(options.range, Some(0.1..=10.0));
    assert_eq!(options.step, Some(0.1));
    let text = fly.field("Message").unwrap();
    assert_eq!(text.options::<TextOptions>().unwrap().max_chars, Some(8));
    assert!(
        Vanilla::default()
            .field("glide")
            .unwrap()
            .options::<()>()
            .is_some()
    );
    let _: <bool as Setting>::Options = ();
}

#[test]
fn gui_iteration_downcast_and_set() {
    let mut fly = Fly::default();
    for mut field in fly.fields_mut() {
        match field.kind() {
            Kind::Int => {
                assert_eq!(field.get::<i32>(), Some(&4));
                assert!(field.get::<u32>().is_none());
                assert_eq!(
                    field.set(7u32).unwrap_err(),
                    SetError {
                        value: 7u32,
                        reason: SetErrorReason::WrongType
                    },
                    "wrong type is rejected"
                );
                field.set(100i32).unwrap();
            }
            Kind::Choice => {
                let choice = field.as_choice_mut().unwrap();
                assert_eq!(choice.names(), ["Legit", "Blatant", "None"]);
                assert!(choice.select_name("none"));
            }
            Kind::Text => assert!(field.update::<String>(|s| s.push_str("привет, мир"))),
            _ => {}
        }
    }
    assert_eq!(fly.offset, 20, "clamped to the range");
    assert_eq!(fly.rotations, Rotations::Off);
    assert_eq!(fly.text, "привет, ", "cut to max_chars");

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

    // A single value from an API.
    configuration::find_mut(&mut fly, "offset")
        .unwrap()
        .deserialize(json!(-100))
        .unwrap();
    assert_eq!(fly.offset, -5);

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
fn binary_roundtrip_in_place() {
    let fly = sample();
    let bytes = fly.to_bytes().unwrap();
    let mut loaded = Fly {
        mode: FlyMode::Motion(Motion {
            speed: 0.5,
            ticks: 3,
        }),
        ..Fly::default()
    };
    loaded.load_bytes(&bytes).unwrap();
    // In place: `ticks` is not persisted and keeps its runtime value.
    assert_eq!(
        loaded.mode,
        FlyMode::Motion(Motion {
            speed: 2.5,
            ticks: 3
        })
    );
    assert_eq!(loaded.rotations, Rotations::Legit);
    assert_eq!(loaded.offset, -3);
    assert_eq!(loaded.text, "привет");
    assert_eq!(loaded.anti_kick, fly.anti_kick);
    assert_eq!(loaded.chances, fly.chances);
    assert_eq!(loaded.to_bytes().unwrap(), bytes);
}

#[test]
fn binary_schema_evolution() {
    // An "old" version of a config, and a "new" one with fields added, removed,
    // reordered and renamed.
    #[derive(Config)]
    struct Old {
        offset: i32,
        removed_field: String,
        legacy_name: u8,
        mode: Rotations,
    }
    #[derive(Config)]
    struct New {
        added: bool,
        mode: Rotations,
        #[config(key = "legacy_name", name = "Renamed")]
        renamed: u8,
        offset: i32,
    }
    let old = Old {
        offset: 11,
        removed_field: "gone".into(),
        legacy_name: 77,
        mode: Rotations::Off,
    };
    let mut new = New {
        added: true,
        ..New::default()
    };
    new.load_bytes(&old.to_bytes().unwrap()).unwrap();
    assert!(new.added);
    assert_eq!(new.offset, 11);
    assert_eq!(new.renamed, 77);
    assert_eq!(new.mode, Rotations::Off);
}

#[test]
fn numbered_ids_are_smaller() {
    #[derive(Config)]
    struct Named {
        a_rather_long_field_name: u8,
        another_long_field_name: u8,
    }
    #[derive(Config)]
    struct Numbered {
        #[config(id = 0)]
        a_rather_long_field_name: u8,
        #[config(id = 1)]
        another_long_field_name: u8,
    }
    let named = Named::default().to_bytes().unwrap();
    let numbered = Numbered::default().to_bytes().unwrap();
    assert!(
        numbered.len() + 40 < named.len(),
        "{} vs {}",
        numbered.len(),
        named.len()
    );
    // JSON keeps the names.
    assert_eq!(
        serde_json::to_value(Numbered::default()).unwrap(),
        json!({
            "a_rather_long_field_name": 0, "another_long_field_name": 0
        })
    );
}

#[test]
fn errors_carry_the_path() {
    let mut fly = Fly::default();
    assert!(fly.load_bytes(b"nope").is_err());

    let error = fly
        .update(json!({ "mode": { "Motion": { "speed": "fast" } } }))
        .unwrap_err();
    assert_eq!(error.path, "mode.Motion.speed");
    let error = fly.update(json!({ "rotations": "Sideways" })).unwrap_err();
    assert_eq!(error.path, "rotations");

    // A binary config where `rotations` was a string. (postbag is not self-describing,
    // so not every type change is detectable; this one is.)
    #[derive(Config)]
    struct Wrong {
        rotations: String,
    }
    let bytes = Wrong {
        rotations: "Sideways".into(),
    }
    .to_bytes()
    .unwrap();
    let error = fly.load_bytes(&bytes).unwrap_err();
    assert_eq!(error.path, "rotations", "{error}");
}

#[test]
fn json_values_and_partial_updates() {
    let fly = sample();
    assert_eq!(
        serde_json::to_value(&fly).unwrap(),
        json!({
            "mode": { "Motion": { "speed": 2.5 } },
            "rotations": "Legit",
            "offset": -3,
            "text": "привет",
            "anti_kick": { "enabled": true, "interval": 12 },
            "chances": [0.25, 0.5],
        })
    );

    let mut copy: Fly = serde_json::from_value(serde_json::to_value(&fly).unwrap()).unwrap();
    assert_eq!(copy.to_bytes().unwrap(), fly.to_bytes().unwrap());

    // Only what changed; display names work too; options apply.
    copy.update(json!({
        "rotations": "none",
        "mode": { "Vanilla": { "glide": true } },
        "offset": 999,
        "Message": "a very long message",
        "unknown": 1,
    }))
    .unwrap();
    assert_eq!(copy.rotations, Rotations::Off);
    assert!(matches!(
        copy.mode,
        FlyMode::Vanilla(Vanilla { glide: true, .. })
    ));
    assert_eq!(copy.offset, 20);
    assert_eq!(copy.text, "a very l");
    assert_eq!(copy.chances, fly.chances);
}

#[test]
fn schema_export_import() {
    let fly = sample();
    let schema = fly.export_schema("Fly");
    let json = serde_json::to_value(&schema).unwrap();
    assert_eq!(json["type"], "group");
    assert_eq!(json["fields"][0]["type"], "mode");
    assert_eq!(json["fields"][0]["value"], "Motion");
    assert_eq!(
        json["fields"][0]["choices"],
        json!(["Vanilla", "Motion", "Off"])
    );
    assert_eq!(
        json["fields"][0]["fields"][0]["description"],
        "Horizontal speed."
    );
    assert_eq!(json["fields"][0]["fields"][0]["suffix"], "b/t");
    assert_eq!(json["fields"][2]["min"], -5);
    assert_eq!(json["fields"][3]["max_chars"], 8);
    assert_eq!(json["fields"][4]["type"], "toggle");
    assert!(json["fields"][4]["fields"][0].get("min").is_some());
    assert_eq!(
        schema.find("mode.speed").unwrap().value,
        NodeValue::Float {
            value: 2.5,
            min: Some(0.1f32.into()),
            max: Some(10.0),
            step: Some(0.1f32.into()),
            suffix: Some("b/t".into()),
        }
    );

    let mut copy = Fly::default();
    copy.import_schema(&serde_json::from_value(json).unwrap())
        .unwrap();
    assert_eq!(copy.to_bytes().unwrap(), fly.to_bytes().unwrap());
}

#[test]
fn configs_are_listeners() {
    let bus = EventBus::new();
    let fly = bus.register(Fly::default());

    bus.emit(&mut Tick);
    fly.with(|fly, _| {
        let FlyMode::Vanilla(v) = &fly.mode else {
            panic!()
        };
        assert_eq!(v.ticks, 1, "the selected mode runs");
        fly.mode.select(1);
    });
    bus.emit(&mut Tick);
    bus.emit(&mut Tick);
    fly.with(|fly, _| {
        let FlyMode::Motion(motion) = &fly.mode else {
            panic!()
        };
        assert_eq!(motion.ticks, 2);
        fly.mode = FlyMode::Off;
    });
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
fn custom_value_type() {
    /// An RGBA color with its own options type.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
    struct Color(u32);

    #[derive(Debug, PartialEq)]
    struct ColorOptions {
        alpha: bool,
    }

    impl Setting for Color {
        type Options = ColorOptions;
        const OPTIONS: ColorOptions = ColorOptions { alpha: false };
    }

    impl configuration::events::EventListener for Color {}

    impl Value for Color {
        fn kind(&self) -> Kind {
            Kind::Text
        }
        fn deserialize_in_place<'de>(
            &mut self,
            field: &Field,
            de: &mut dyn erased_serde::Deserializer<'de>,
        ) -> Result<(), erased_serde::Error> {
            *self = erased_serde::deserialize(de)?;
            self.normalize(field);
            Ok(())
        }
        fn export(&self, _: &Field) -> NodeValue {
            NodeValue::Text {
                value: format!("#{:08x}", self.0),
                max_chars: None,
                multiline: false,
            }
        }
        fn normalize(&mut self, field: &Field) {
            if !field.options::<ColorOptions>().is_some_and(|o| o.alpha) {
                self.0 |= 0xff00_0000;
            }
        }
    }

    #[derive(Config)]
    struct Hud {
        #[config(default = Color(0x8000ff00), alpha)]
        color: Color,
        opaque: Color,
    }
    let hud = Hud::default();
    let mut copy = Hud {
        color: Color(0),
        opaque: Color(0),
    };
    copy.load_bytes(&hud.to_bytes().unwrap()).unwrap();
    assert_eq!(copy.color, Color(0x8000ff00));
    copy.update(json!({ "color": 0x12345678, "opaque": 0x12345678 }))
        .unwrap();
    assert_eq!(
        (copy.color, copy.opaque),
        (Color(0x12345678), Color(0xff345678))
    );
}

#[derive(Config)]
struct Range {
    #[config(range = 0..=100, on_changed = Self::fix_max)]
    min: u32,
    #[config(range = 0..=100, default = 50, on_changed = Self::fix_min)]
    max: u32,
}

impl Range {
    fn fix_max(&mut self) {
        self.max = self.max.max(self.min);
    }

    fn fix_min(&mut self) {
        self.min = self.min.min(self.max);
    }
}

#[derive(Config, Debug, PartialEq, Eq)]
enum Target {
    Players,
    Mobs,
}

#[derive(Config)]
#[config(on_changed = Self::any_changed)]
struct Aura {
    target: Target,
    #[config(visible = Self::is_mobs)]
    passive: bool,
    delay: Range,
    #[config(skip)]
    changes: Vec<&'static str>,
}

impl Aura {
    fn is_mobs(&self) -> bool {
        self.target == Target::Mobs
    }

    fn any_changed(&mut self, field: &'static Field) {
        self.changes.push(field.name);
    }
}

#[test]
fn change_hooks_and_visibility() {
    let mut aura = Aura::default();
    aura.set("delay.min", 80u32).unwrap();
    assert_eq!((aura.delay.min, aura.delay.max), (80, 80));
    assert_eq!(aura.changes, ["delay"]);
    assert_eq!(
        aura.set("delay.min", 1.0f32).unwrap_err().reason,
        SetErrorReason::WrongType
    );
    assert_eq!(
        aura.set("delay.nope", 1u32).unwrap_err().reason,
        SetErrorReason::NotFound
    );
    assert_eq!(aura.get::<u32>("delay.max"), Some(&80));

    // Deserialization runs the hooks too.
    aura.update(serde_json::json!({ "delay": { "max": 10 }, "target": "Mobs" }))
        .unwrap();
    assert_eq!((aura.delay.min, aura.delay.max), (10, 10));
    assert_eq!(aura.changes, ["delay", "delay", "target"]);

    let bytes = aura.to_bytes().unwrap();
    let mut loaded = Aura::default();
    loaded.load_bytes(&bytes).unwrap();
    assert_eq!(loaded.delay.min, 10);

    let schema = aura.export_schema("Aura");
    assert!(schema.find("passive").unwrap().visible);
    aura.set("target", Target::Players).unwrap();
    let schema = aura.export_schema("Aura");
    assert!(!schema.find("passive").unwrap().visible);
    let json = serde_json::to_value(schema.find("passive").unwrap()).unwrap();
    assert_eq!(json["visible"], false);

    // Tags for an array list.
    assert_eq!(aura.target.to_tag().as_deref(), Some("Players"));
    assert_eq!(aura.delay.max.to_tag().as_deref(), Some("10"));
}
