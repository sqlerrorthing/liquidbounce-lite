use configuration::{Config, Modes};

/// How to draw a picture that has another size than the screen has.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filtering {
    Nearest,
    Linear,
}

/// Next to each other, until the screen is full.
#[derive(Config, Debug)]
pub struct Repeat {
    #[config(range = 16..=2048, default = 256, suffix = "px")]
    pub tile_width: u32,
}

/// Where a picture goes on the screen.
#[derive(Config, Debug)]
pub enum Mapping {
    Repeat(Repeat),
    /// Over the whole screen, with the screen's proportions.
    Stretch,
    /// Over the whole screen, with its own proportions.
    Cover,
}

#[derive(Config, Debug)]
pub struct Offset {
    #[config(suffix = "px")]
    pub x: f32,
    #[config(suffix = "px")]
    pub y: f32,
}

/// Shows a picture where an entity is behind something.
#[derive(Config, Debug)]
pub struct Image {
    /// The path of a PNG or JPEG file.
    pub file: String,
    pub mapping: Modes<Mapping>,
    pub filtering: Filtering,
    pub offset: Offset,
}

impl Image {
    /// The size and then the position of a picture, in pixels of the screen.
    #[allow(clippy::cast_precision_loss)]
    pub fn placement(&self, screen: (u32, u32), picture: (u32, u32)) -> [f32; 4] {
        let screen = (screen.0 as f32, screen.1 as f32);
        let picture = (picture.0 as f32, picture.1 as f32);
        let [width, height, x, y] = match self.mapping.get() {
            Mapping::Repeat(repeat) => {
                let width = repeat.tile_width as f32;
                [width, width * picture.1 / picture.0, 0.0, 0.0]
            }
            Mapping::Stretch => [screen.0, screen.1, 0.0, 0.0],
            Mapping::Cover => {
                let scale = (screen.0 / picture.0).max(screen.1 / picture.1);
                let (width, height) = (picture.0 * scale, picture.1 * scale);
                let middle = ((screen.0 - width) / 2.0, (screen.1 - height) / 2.0);
                [width, height, middle.0, middle.1]
            }
        };
        [width, height, x + self.offset.x, y + self.offset.y]
    }

    /// Whether the picture goes on after its end.
    pub fn repeats(&self) -> bool {
        matches!(self.mapping.get(), Mapping::Repeat(_))
    }
}
