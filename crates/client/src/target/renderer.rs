//! Marks for the target of a module.

mod hearts;
mod image;

use configuration::{Color, Config, Modes};

use crate::event::{OverlayRenderEvent, WorldRenderEvent};
use crate::render::{LIQUID_BOUNCE, OverlayShape, Picture, Shape, clock};
use crate::world::Entity;
use crate::{Aabb, DVec3, Vec2};

pub use hearts::{Hearts, Orbit};
pub use image::{Builtin, Custom, Image, Preset, Rotate, Scale, Source};

const DEFAULT_COLOR: Color = LIQUID_BOUNCE.with_alpha(100);
const DEFAULT_OUTLINE: Color = Color::rgb(0x00, 0x7C, 0xFF);

/// Marks the target of a module.
#[derive(Config, Debug)]
pub struct TargetRenderer {
    pub mode: Modes<Mark>,
}

impl TargetRenderer {
    /// Draws the mark, if it is one in the world.
    pub fn draw(&mut self, event: &mut WorldRenderEvent, target: impl FnOnce() -> Option<Entity>) {
        let mark = self.mode.get_mut();
        if mark.is_overlay() {
            return;
        }
        let Some(target) = target() else {
            return;
        };
        match mark {
            Mark::Legacy(mark) => mark.draw(event, &target),
            Mark::Circle(mark) => mark.draw(event, &target),
            Mark::Image(mark) => mark.draw(event, &target),
            Mark::GlowingCircle(mark) => mark.draw(event, &target),
            Mark::Ghost(mark) => mark.draw(event, &target),
            Mark::Hearts(mark) => mark.draw(event, &target),
            Mark::Torus(mark) => mark.draw(event, &target),
            Mark::Text2D(_) | Mark::Arrow(_) => {}
        }
    }

    /// Draws the mark, if it is one over the world.
    pub fn draw_overlay(
        &self,
        event: &mut OverlayRenderEvent,
        target: impl FnOnce() -> Option<Entity>,
    ) {
        let mark = self.mode.get();
        if !mark.is_overlay() {
            return;
        }
        let Some(target) = target() else {
            return;
        };
        match mark {
            Mark::Text2D(mark) => mark.draw(event, &target),
            Mark::Arrow(mark) => mark.draw(event, &target),
            _ => {}
        }
    }
}

/// What a target is marked with.
#[derive(Config, Debug)]
pub enum Mark {
    Legacy(Legacy),
    Circle(Circle),
    Image(Image),
    #[config(default)]
    GlowingCircle(GlowingCircle),
    Ghost(Ghost),
    Hearts(Hearts),
    Torus(Torus),
    Text2D(Text2D),
    Arrow(Arrow),
}

impl Mark {
    fn is_overlay(&self) -> bool {
        matches!(self, Self::Text2D(_) | Self::Arrow(_))
    }
}

/// How high above the feet of the target its mark is.
#[derive(Config, Debug)]
pub enum HeightMode {
    Feet(Feet),
    Top(Top),
    /// A part of the height of the target.
    Relative(Relative),
    /// The lower the health of the target, the lower.
    Health,
    /// Goes up and down.
    Animated(Animated),
}

#[derive(Config, Debug)]
pub struct Feet {
    #[config(range = -1.0..=1.0)]
    pub offset: f32,
}

#[derive(Config, Debug)]
pub struct Top {
    #[config(range = -1.0..=1.0)]
    pub offset: f32,
}

#[derive(Config, Debug)]
pub struct Relative {
    /// 0 is at the feet, and 1 at the top.
    #[config(range = -0.5..=1.5, default = 0.5)]
    pub height: f32,
}

#[derive(Config, Debug)]
pub struct Animated {
    #[config(range = 0.01..=1.0, default = 0.18)]
    pub speed: f32,
    /// How far it goes up and down.
    #[config(range = 0.1..=1.0, default = 0.4)]
    pub height_multiplier: f32,
    #[config(range = 0.0..=2.0, default = 1.3)]
    pub height_offset: f32,
    /// How much later the glow follows.
    #[config(range = -3.1..=3.1, default = -1.0)]
    pub glow_offset: f32,
}

impl HeightMode {
    fn height(&self, target: &Entity, partial_ticks: f32) -> f64 {
        match self {
            Self::Feet(mode) => mode.offset.into(),
            Self::Top(mode) => target.height() + f64::from(mode.offset),
            Self::Relative(mode) => target.height() * f64::from(mode.height),
            Self::Health if target.max_health() <= 0.0 => 0.0,
            Self::Health => {
                let left = (target.health() / target.max_health()).min(1.0);
                target.height() * f64::from(left)
            }
            Self::Animated(mode) => mode.height(target, partial_ticks, 0.0),
        }
    }

    /// The same for the end of the glow. `None` if that does not move on its own.
    fn glow_height(&self, target: &Entity, partial_ticks: f32) -> Option<f64> {
        match self {
            Self::Animated(mode) => Some(mode.height(target, partial_ticks, mode.glow_offset)),
            _ => None,
        }
    }

    /// The point of the target at this height.
    fn point(&self, target: &Entity, partial_ticks: f32) -> DVec3 {
        target.position_at(partial_ticks) + DVec3::Y * self.height(target, partial_ticks)
    }
}

impl Animated {
    #[allow(clippy::cast_precision_loss)]
    fn height(&self, target: &Entity, partial_ticks: f32, offset: f32) -> f64 {
        let time = (target.age() as f32 + partial_ticks) * self.speed + offset;
        (time.sin() * self.height_multiplier + self.height_offset).into()
    }
}

/// A box over the head.
#[derive(Config, Debug)]
pub struct Legacy {
    #[config(range = 0.1..=2.0, default = 0.5)]
    pub size: f32,
    #[config(range = 0.02..=2.0, default = 0.1)]
    pub height: f32,
    #[config(default = DEFAULT_COLOR)]
    pub color: Color,
    #[config(range = 0.0..=1.0, default = 0.1)]
    pub extra_y_offset: f32,
}

impl Legacy {
    fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        let height = target.height() + f64::from(self.extra_y_offset);
        let bottom = target.position_at(event.partial_ticks) + DVec3::Y * height;
        let size = f64::from(self.size);
        let half = DVec3::new(size, 0.0, size);
        event.draw(Shape::Box {
            area: Aabb::new(bottom - half, bottom + half.with_y(f64::from(self.height))),
            color: self.color,
        });
    }
}

#[derive(Config, Debug)]
pub struct Circle {
    #[config(range = 0.1..=2.0, default = 0.85)]
    pub radius: f32,
    /// The radius of the hole in it.
    #[config(range = 0.0..=2.0)]
    pub inner_radius: f32,
    pub height_mode: Modes<HeightMode>,
    #[config(default = DEFAULT_COLOR)]
    pub outer_color: Color,
    #[config(default = DEFAULT_COLOR)]
    pub inner_color: Color,
    #[config(default = DEFAULT_OUTLINE)]
    pub outline_color: Color,
}

impl Circle {
    fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        let center = self.height_mode.point(target, event.partial_ticks);
        event.draw(Shape::Disk {
            center,
            radius: self.radius,
            hole: self.inner_radius.min(self.radius),
            inner_color: self.inner_color,
            outer_color: self.outer_color,
        });
        event.draw(Shape::Circle {
            center,
            radius: self.radius,
            color: self.outline_color,
        });
    }
}

/// A circle with a wall of light.
#[derive(Config, Debug)]
pub struct GlowingCircle {
    #[config(range = 0.1..=2.0, default = 0.85)]
    pub radius: f32,
    pub height_mode: Modes<HeightMode>,
    #[config(default = DEFAULT_COLOR)]
    pub outer_color: Color,
    /// The color where the light ends.
    #[config(default = LIQUID_BOUNCE.with_alpha(0))]
    pub glow_color: Color,
    #[config(range = -1.0..=1.0, default = 0.3)]
    pub glow_height: f32,
    #[config(default = DEFAULT_OUTLINE)]
    pub outline_color: Color,
}

impl GlowingCircle {
    #[allow(clippy::cast_possible_truncation)]
    fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        let partial_ticks = event.partial_ticks;
        let center = self.height_mode.point(target, partial_ticks);
        let glow = self.height_mode.glow_height(target, partial_ticks);
        let glow_height = match glow {
            Some(glow) => (glow - self.height_mode.height(target, partial_ticks)) as f32,
            None => self.glow_height,
        };
        event.draw(Shape::Tube {
            center,
            radius: self.radius,
            height: glow_height,
            bottom_color: self.outer_color,
            top_color: self.glow_color,
        });
        event.draw(Shape::Disk {
            center,
            radius: self.radius,
            hole: 0.0,
            inner_color: self.outer_color,
            outer_color: self.outer_color,
        });
        event.draw(Shape::Circle {
            center,
            radius: self.radius,
            color: self.outline_color,
        });
    }
}

/// Three lights with a tail, which fly around the target.
#[derive(Config, Debug)]
pub struct Ghost {
    #[config(default = Color::rgb(0, 0, 255))]
    pub color: Color,
    #[config(range = 0.4..=0.7, default = 0.5)]
    pub size: f32,
    #[config(range = 15..=40, default = 25)]
    pub length: u32,
}

impl Ghost {
    fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        /// How far the lights are from the middle.
        const RADIUS: f64 = 0.67;
        /// How much less of each part of the tail one sees.
        const FADE: u32 = 15;

        let middle = target.position_at(event.partial_ticks) + DVec3::new(0.2, 1.25, 0.0);
        let (right, up) = (event.camera.right(), event.camera.up());
        let half = f64::from(self.size) / 2.0;
        // Where the original anchors the pictures.
        let corner = up.as_dvec3() * half - DVec3::new(half, half, 0.0);
        let now = clock().as_secs_f64() * 1000.0;
        let spacing = 10.0 + f64::from(self.length) * 0.2;
        let paths: [fn(f64, f64) -> DVec3; 3] = [
            |sin, cos| DVec3::new(sin, cos, -cos),
            |sin, cos| DVec3::new(-sin, sin, -cos),
            |sin, cos| DVec3::new(-sin, -sin, cos),
        ];
        for path in paths {
            for part in 0..self.length {
                let alpha = u32::from(self.color.a).saturating_sub(part * FADE);
                let Some(alpha) = u8::try_from(alpha).ok().filter(|alpha| *alpha > 0) else {
                    break;
                };
                let angle = 0.15 * (now - f64::from(part) * spacing) / 30.0;
                let (sin, cos) = angle.sin_cos();
                let light = Shape::Picture {
                    picture: Picture::Glow,
                    center: middle + path(sin, cos) * RADIUS + corner,
                    width: right * self.size,
                    height: up * self.size,
                    color: self.color.with_alpha(alpha),
                };
                event.draw(light.covered(true));
            }
        }
    }
}

/// A ring that mirrors the world.
#[derive(Config, Debug)]
pub struct Torus {
    #[config(range = 0.2..=2.0, default = 0.8)]
    pub radius: f32,
    #[config(range = 0.01..=0.5, default = 0.07)]
    pub thickness: f32,
    #[config(default = LIQUID_BOUNCE)]
    pub color: Color,
    #[config(range = 0.0..=1.0, default = 0.85)]
    pub reflectivity: f32,
    #[config(default = HeightMode::Animated(Animated::default()).into())]
    pub height_mode: Modes<HeightMode>,
}

impl Torus {
    fn draw(&self, event: &mut WorldRenderEvent, target: &Entity) {
        let ring = Shape::Torus {
            center: self.height_mode.point(target, event.partial_ticks),
            radius: self.radius,
            thickness: self.thickness,
            reflectivity: self.reflectivity,
            color: self.color,
        };
        event.draw(ring.covered(true));
    }
}

/// Text on the screen, where the target is.
#[derive(Config, Debug)]
pub struct Text2D {
    #[config(range = 0.01..=10.0, default = 1.0)]
    pub scale: f32,
    #[config(default = true)]
    pub shadow: bool,
    #[config(default = Color::rgb(255, 0, 0))]
    pub color: Color,
    /// The lines of the text.
    #[config(default = vec!["TARGET".to_owned()])]
    pub text: Vec<String>,
    pub height_mode: Modes<HeightMode>,
}

impl Text2D {
    #[allow(clippy::cast_precision_loss)]
    fn draw(&self, event: &mut OverlayRenderEvent, target: &Entity) {
        /// The size of LiquidBounce's font at a scale of 1.
        const SIZE: f32 = 43.0;
        /// From one line to the next, for a font of the size 1.
        const LINE_HEIGHT: f32 = 1.2;

        let point = self.height_mode.point(target, event.partial_ticks);
        let Some(center) = event.project(point) else {
            return;
        };
        let size = SIZE * self.scale;
        for (index, text) in self.text.iter().enumerate() {
            event.draw(OverlayShape::Text {
                text: text.clone(),
                center: center + Vec2::Y * (index as f32 * size * LINE_HEIGHT),
                size,
                shadow: self.shadow,
                color: self.color,
            });
        }
    }
}

/// An arrow on the screen that points down at the target.
#[derive(Config, Debug)]
pub struct Arrow {
    #[config(default = Color::rgb(255, 0, 0))]
    pub color: Color,
    #[config(default = Color::TRANSPARENT)]
    pub outline_color: Color,
    #[config(range = 0.5..=20.0, default = 1.5)]
    pub size: f32,
}

impl Arrow {
    fn draw(&self, event: &mut OverlayRenderEvent, target: &Entity) {
        let head = target.position_at(event.partial_ticks) + DVec3::Y * target.height();
        let Some(tip) = event.project(head) else {
            return;
        };
        let (width, height) = (5.0 * self.size, 10.0 * self.size);
        event.draw(OverlayShape::Triangle {
            corners: [
                tip + Vec2::new(-width, -height),
                tip,
                tip + Vec2::new(width, -height),
            ],
            color: self.color,
            outline_color: self.outline_color,
        });
    }
}
