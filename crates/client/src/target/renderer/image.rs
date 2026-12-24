use configuration::{Axis, Color, Config, Curve, Modes};

use super::HeightMode;
use crate::event::WorldRenderEvent;
use crate::render::{Picture, Shape, clock};
use crate::world::Entity;

/// A picture that always faces you.
#[derive(Config, Debug)]
pub struct Image {
    pub source: Modes<Source>,
    pub scale: Scale,
    /// Multiplies the colors of the picture.
    #[config(default = Color::WHITE)]
    pub color_modulator: Color,
    pub rotate: Rotate,
    pub height_mode: Modes<HeightMode>,
}

/// Where the picture comes from.
#[derive(Config, Debug)]
pub enum Source {
    Custom(Custom),
    Builtin(Builtin),
}

#[derive(Config, Debug)]
pub struct Custom {
    /// The path of a PNG or JPEG file.
    pub file: String,
}

#[derive(Config, Debug)]
pub struct Builtin {
    pub preset: Preset,
}

#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Marker1,
    Marker2,
}

/// The size of the picture, in blocks.
#[derive(Config, Debug)]
pub struct Scale {
    #[config(default = 1.0)]
    pub x: f32,
    #[config(default = 1.0)]
    pub y: f32,
}

/// Turns the picture.
#[derive(Config, Debug)]
pub struct Rotate {
    /// How far it is turned at which part of the period.
    #[config(
        x = Axis::new("Progress", 0.0..=1.0).with_step(0.05),
        y = Axis::new("Degrees", -180.0..=180.0).with_step(15.0),
        default = Curve::new([(0.0, 0.0), (1.0, 0.0)])
    )]
    pub curve: Curve,
    /// How long it takes to get to the end of the curve.
    #[config(range = 10..=20_000, default = 1000, suffix = "ms")]
    pub period: u32,
    /// Turns back the same way, instead of starting again.
    #[config(default = true)]
    pub symmetric: bool,
}

impl Rotate {
    /// The degrees at a time, in milliseconds.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn degrees_at(&self, millis: u128) -> f32 {
        let period = u128::from(self.period);
        let progress = |millis: u128| millis as f32 / period as f32;
        self.curve.at(if self.symmetric {
            let progress = progress(millis % (period * 2));
            progress.min(2.0 - progress)
        } else {
            progress(millis % period)
        })
    }
}

impl Image {
    pub(super) fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        let picture = match self.source.get() {
            Source::Custom(source) if source.file.is_empty() => return,
            Source::Custom(source) => Picture::File(source.file.clone()),
            Source::Builtin(source) => match source.preset {
                Preset::Marker1 => Picture::Marker1,
                Preset::Marker2 => Picture::Marker2,
            },
        };
        let (right, up) = (event.camera.right(), event.camera.up());
        let angle = self.rotate.degrees_at(clock().as_millis()).to_radians();
        let (sin, cos) = angle.sin_cos();
        event.draw(Shape::Picture {
            picture,
            center: self.height_mode.point(target, event.partial_ticks),
            width: (right * cos + up * sin) * self.scale.x,
            height: (up * cos - right * sin) * self.scale.y,
            color: self.color_modulator,
        });
    }
}
