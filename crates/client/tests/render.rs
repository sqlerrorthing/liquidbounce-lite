//! The modules that show something.

use client::modules::render::chams::{Image, Mapping};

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
