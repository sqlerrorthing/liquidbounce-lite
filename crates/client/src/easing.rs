use configuration::Config;

/// How a value gets from its start to its end; LiquidBounce's `Easing`.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    #[config(default)]
    Linear,
    QuadIn,
    QuadOut,
    QuadInOut,
    ExponentialIn,
    ExponentialOut,
    /// Is at the end at once.
    None,
}

impl Easing {
    /// How much of the way is done after `x` of the time, both from 0 to 1.
    pub fn transform(self, x: f32) -> f32 {
        match self {
            Self::Linear => x,
            Self::QuadIn => x * x,
            Self::QuadOut => 1.0 - (1.0 - x) * (1.0 - x),
            Self::QuadInOut => 2.0 * (1.0 - x) * x * x + x * x,
            Self::ExponentialIn if x == 0.0 => 0.0,
            Self::ExponentialIn => (10.0 * x - 10.0).exp2(),
            Self::ExponentialOut if x == 1.0 => 1.0,
            Self::ExponentialOut => 1.0 - (-10.0 * x).exp2(),
            Self::None => 1.0,
        }
    }
}
