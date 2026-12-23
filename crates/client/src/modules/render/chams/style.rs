use configuration::{Color, Config};

/// Farther from the silhouettes than this, the shaders do not measure distances.
const MAX_RANGE: f32 = 64.0;

/// Makes the group of a [`Style`], with the settings that all of them have.
macro_rules! style {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$field_meta:meta])* $field:ident: $type:ty,)* }
    ) => {
        $(#[$meta])*
        #[derive(Config, Debug, Clone, Copy)]
        pub struct $name {
            #[config(range = 0.0..=1.0, default = 1.0)]
            pub opacity: f32,
            #[config(range = 1.0..=4.0, default = 1.0)]
            pub brightness: f32,
            /// How well you see the effect inside the silhouettes.
            #[config(range = 0.0..=1.0, default = 0.35)]
            pub fill: f32,
            $($(#[$field_meta])* pub $field: $type,)*
        }

        impl $name {
            fn effect<const N: usize>(&self, range: f32, values: [f32; N]) -> Effect {
                let mut params = [0.0; 8];
                params[..N].copy_from_slice(&values);
                Effect {
                    params,
                    accent: Color::WHITE,
                    range: range.clamp(1.0, MAX_RANGE),
                    opacity: self.opacity,
                    brightness: self.brightness,
                }
            }
        }
    };
}

style! {
    /// A glow that gets weaker with the distance.
    Smooth {
        #[config(range = 1.0..=32.0, default = 6.0, suffix = "px")]
        radius: f32,
        #[config(range = 0.5..=4.0, default = 1.6)]
        falloff: f32,
        #[config(range = 0.0..=2.0, default = 1.0)]
        intensity: f32,
    }
}

style! {
    /// A line around the entity.
    Outline {
        #[config(range = 0.5..=8.0, default = 2.0, suffix = "px")]
        width: f32,
        #[config(range = 0.1..=4.0, default = 1.0, suffix = "px")]
        softness: f32,
        #[config(range = 0.0..=24.0, default = 6.0, suffix = "px")]
        glow_radius: f32,
        #[config(range = 0.0..=1.0, default = 0.35)]
        glow_intensity: f32,
    }
}

style! {
    /// A bright line with a pulsing glow.
    Neon {
        core_color: Color,
        #[config(range = 0.0..=1.0, default = 0.7)]
        core_mix: f32,
        #[config(range = 0.5..=6.0, default = 1.5, suffix = "px")]
        core_width: f32,
        #[config(range = 1.0..=32.0, default = 12.0, suffix = "px")]
        bloom_radius: f32,
        #[config(range = 0.0..=3.0, default = 1.2)]
        bloom_intensity: f32,
        #[config(range = 0.0..=4.0, default = 0.5, suffix = "Hz")]
        pulse_speed: f32,
        #[config(range = 0.0..=1.0, default = 0.25)]
        pulse_amount: f32,
    }
}

style! {
    /// A line in all colors.
    Rainbow {
        #[config(range = 0.5..=8.0, default = 2.0, suffix = "px")]
        width: f32,
        #[config(range = 0.0..=24.0, default = 6.0, suffix = "px")]
        glow_radius: f32,
        #[config(range = 0.0..=1.0, default = 0.5)]
        glow_intensity: f32,
        #[config(range = -2.0..=2.0, default = 0.35)]
        speed: f32,
        #[config(range = 50.0..=2000.0, default = 400.0, suffix = "px")]
        spread: f32,
        #[config(range = 0.0..=1.0, default = 0.85)]
        saturation: f32,
        /// How much of the entity's own color to keep.
        #[config(range = 0.0..=1.0)]
        entity_mix: f32,
    }
}

style! {
    /// Rings that move away from the entity.
    Ripple {
        #[config(range = 4.0..=64.0, default = 28.0, suffix = "px")]
        reach: f32,
        #[config(range = 3.0..=32.0, default = 10.0, suffix = "px")]
        spacing: f32,
        #[config(range = 0.5..=8.0, default = 2.0, suffix = "px")]
        ring_width: f32,
        #[config(range = -64.0..=64.0, default = 16.0, suffix = "px/s")]
        speed: f32,
        #[config(range = 0.0..=6.0, default = 1.5, suffix = "px")]
        edge_width: f32,
    }
}

style! {
    /// Moving stripes.
    Hologram {
        stripe_color: Color,
        #[config(range = 0.0..=1.0, default = 0.55)]
        stripes: f32,
        #[config(range = 2.0..=32.0, default = 6.0, suffix = "px")]
        spacing: f32,
        #[config(range = 0.0..=180.0, default = 90.0, suffix = "°")]
        angle: f32,
        #[config(range = -8.0..=8.0, default = 1.0)]
        speed: f32,
        #[config(range = 0.5..=6.0, default = 1.5, suffix = "px")]
        edge_width: f32,
        #[config(range = 0.0..=1.0, default = 0.15)]
        flicker: f32,
    }
}

style! {
    /// Dots that get smaller with the distance.
    Halftone {
        #[config(range = 2.0..=48.0, default = 12.0, suffix = "px")]
        reach: f32,
        #[config(range = 3.0..=24.0, default = 5.0, suffix = "px")]
        cell_size: f32,
        #[config(range = 0.2..=1.5, default = 0.9)]
        dot_scale: f32,
        #[config(range = 0.0..=4.0, default = 1.0, suffix = "px")]
        edge_width: f32,
    }
}

style! {
    /// A line for each of red, green and blue.
    Chromatic {
        #[config(range = 0.5..=8.0, default = 2.0, suffix = "px")]
        width: f32,
        #[config(range = 0.0..=12.0, default = 3.0, suffix = "px")]
        split: f32,
        #[config(range = -8.0..=8.0, default = 1.5, suffix = "rad/s")]
        speed: f32,
        #[config(range = 0.0..=1.0, default = 0.3)]
        tint: f32,
        #[config(range = 0.0..=16.0, default = 3.0, suffix = "px")]
        glow_radius: f32,
    }
}

style! {
    /// Flames.
    Aura {
        #[config(range = 2.0..=32.0, default = 6.0, suffix = "px")]
        radius: f32,
        #[config(range = 0.0..=48.0, default = 16.0, suffix = "px")]
        height: f32,
        #[config(range = 0.0..=16.0, default = 3.0, suffix = "px")]
        sway: f32,
        #[config(range = 4.0..=64.0, default = 10.0, suffix = "px")]
        scale: f32,
        #[config(range = 0.0..=6.0, default = 1.5)]
        speed: f32,
        #[config(range = 0.0..=3.0, default = 1.2)]
        intensity: f32,
        #[config(range = 0.0..=1.0, default = 0.3)]
        heat: f32,
    }
}

/// What the effect looks like.
#[derive(Config, Debug)]
pub enum Style {
    Smooth(Smooth),
    Outline(Outline),
    #[config(default)]
    Neon(Neon),
    Rainbow(Rainbow),
    Ripple(Ripple),
    Hologram(Hologram),
    Halftone(Halftone),
    Chromatic(Chromatic),
    Aura(Aura),
}

/// The settings of a [`Style`], as its shader reads them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    /// Mean something else in each shader. Unused ones are 0.
    pub params: [f32; 8],
    pub accent: Color,
    /// How far from the silhouettes the style draws, in pixels.
    pub range: f32,
    pub opacity: f32,
    pub brightness: f32,
}

impl Style {
    #[rustfmt::skip]
    pub fn effect(&self) -> Effect {
        match self {
            Self::Smooth(it) => it.effect(
                it.radius,
                [it.radius, it.falloff, it.intensity, it.fill],
            ),
            Self::Outline(it) => it.effect(
                it.width + it.glow_radius + it.softness,
                [it.width, it.softness, it.glow_radius, it.glow_intensity, it.fill],
            ),
            Self::Neon(it) => Effect {
                accent: it.core_color,
                ..it.effect(
                    it.core_width.max(it.bloom_radius * 2.0),
                    [
                        it.core_width, it.bloom_radius, it.bloom_intensity, it.fill,
                        it.core_mix, it.pulse_speed, it.pulse_amount,
                    ],
                )
            },
            Self::Rainbow(it) => it.effect(
                it.width + it.glow_radius,
                [
                    it.width, it.glow_radius, it.glow_intensity, it.fill,
                    it.speed, it.spread, it.saturation, it.entity_mix,
                ],
            ),
            Self::Ripple(it) => it.effect(
                it.reach,
                [it.spacing, it.ring_width, it.speed, it.edge_width, it.fill],
            ),
            Self::Hologram(it) => {
                let (sin, cos) = it.angle.to_radians().sin_cos();
                Effect {
                    accent: it.stripe_color,
                    ..it.effect(
                        it.edge_width + 8.0,
                        [
                            it.spacing, cos, sin, it.speed,
                            it.stripes, it.fill, it.edge_width, it.flicker,
                        ],
                    )
                }
            }
            Self::Halftone(it) => it.effect(
                it.reach + it.cell_size,
                [it.cell_size, it.dot_scale, it.fill, it.edge_width],
            ),
            Self::Chromatic(it) => it.effect(
                it.width + it.glow_radius + it.split,
                [it.width, it.split, it.speed, it.tint, it.glow_radius, it.fill],
            ),
            Self::Aura(it) => it.effect(
                it.radius + it.height + it.sway,
                [
                    it.radius, it.height, it.sway, it.scale,
                    it.speed, it.intensity, it.heat, it.fill,
                ],
            ),
        }
    }
}
