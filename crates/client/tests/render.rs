//! The modules that show something.

use client::modules::client::Targets;
use client::modules::render::chams::{Image, Mapping};
use client::target::{EntityStatus, TargetCategory, VisualAllow};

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
