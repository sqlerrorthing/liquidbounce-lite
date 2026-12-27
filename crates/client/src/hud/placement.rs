use configuration::Config;
use glam::Vec2;

/// How far an element can be from its anchor.
pub const OFFSET_LIMIT: i32 = 4000;
/// The offsets the editor rounds to.
const GRID: f32 = 10.0;
/// How close edges have to be to stick together.
const MAGNET: f32 = 6.0;

/// What of the screen the horizontal offset counts from.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalAnchor {
    /// From the left edge.
    Left,
    /// From the middle of the screen to the left side of the element.
    Center,
    /// From the middle of the screen to the middle of the element.
    CenterTranslated,
    /// From the right edge, to the left.
    Right,
}

/// What of the screen the vertical offset counts from.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAnchor {
    Top,
    Center,
    CenterTranslated,
    /// From the bottom edge, upwards.
    Bottom,
}

/// Where an element is; LiquidBounce's `Alignment`. Elements that change their size stay at
/// their anchor.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    #[config(default = HorizontalAnchor::Left)]
    pub horizontal: HorizontalAnchor,
    #[config(range = -OFFSET_LIMIT..=OFFSET_LIMIT, suffix = "px")]
    pub horizontal_offset: i32,
    #[config(default = VerticalAnchor::Top)]
    pub vertical: VerticalAnchor,
    #[config(range = -OFFSET_LIMIT..=OFFSET_LIMIT, suffix = "px")]
    pub vertical_offset: i32,
    /// Higher ones are over the others.
    pub layer: u32,
}

/// A place on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub position: Vec2,
    pub size: Vec2,
}

/// The same for both axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    Start,
    Center,
    CenterTranslated,
    End,
}

impl Anchor {
    /// Where something starts that is so far from the anchor.
    fn position(self, offset: f32, size: f32, screen: f32) -> f32 {
        match self {
            Self::Start => offset,
            Self::Center => screen / 2.0 + offset,
            Self::CenterTranslated => (screen - size) / 2.0 + offset,
            Self::End => screen - size - offset,
        }
    }

    /// The other way around.
    fn offset(self, position: f32, size: f32, screen: f32) -> f32 {
        match self {
            Self::End => screen - size - position,
            _ => position - self.position(0.0, size, screen),
        }
    }
}

impl From<HorizontalAnchor> for Anchor {
    fn from(anchor: HorizontalAnchor) -> Self {
        match anchor {
            HorizontalAnchor::Left => Self::Start,
            HorizontalAnchor::Center => Self::Center,
            HorizontalAnchor::CenterTranslated => Self::CenterTranslated,
            HorizontalAnchor::Right => Self::End,
        }
    }
}

impl From<VerticalAnchor> for Anchor {
    fn from(anchor: VerticalAnchor) -> Self {
        match anchor {
            VerticalAnchor::Top => Self::Start,
            VerticalAnchor::Center => Self::Center,
            VerticalAnchor::CenterTranslated => Self::CenterTranslated,
            VerticalAnchor::Bottom => Self::End,
        }
    }
}

impl Placement {
    pub const fn new(
        horizontal: HorizontalAnchor,
        horizontal_offset: i32,
        vertical: VerticalAnchor,
        vertical_offset: i32,
    ) -> Self {
        Self {
            horizontal,
            horizontal_offset,
            vertical,
            vertical_offset,
            layer: 0,
        }
    }

    /// Whether it is on the left side of the screen. The middle is not.
    pub const fn is_left(&self) -> bool {
        match self.horizontal {
            HorizontalAnchor::Left => true,
            HorizontalAnchor::Right => false,
            HorizontalAnchor::Center | HorizontalAnchor::CenterTranslated => {
                self.horizontal_offset < 0
            }
        }
    }

    /// Whether it is in the lower half of the screen. The middle is not.
    pub const fn is_bottom(&self) -> bool {
        match self.vertical {
            VerticalAnchor::Top => false,
            VerticalAnchor::Bottom => true,
            VerticalAnchor::Center | VerticalAnchor::CenterTranslated => self.vertical_offset > 0,
        }
    }

    /// Moves by this many pixels to the right and down.
    pub fn shift(&mut self, (right, down): (i32, i32)) {
        let shifted = |offset: i32, by: i32, is_end: bool| {
            let offset = if is_end { offset - by } else { offset + by };
            offset.clamp(-OFFSET_LIMIT, OFFSET_LIMIT)
        };
        let is_right = self.horizontal == HorizontalAnchor::Right;
        self.horizontal_offset = shifted(self.horizontal_offset, right, is_right);
        let is_bottom = self.vertical == VerticalAnchor::Bottom;
        self.vertical_offset = shifted(self.vertical_offset, down, is_bottom);
    }

    /// The top left corner of something with this `size`.
    #[allow(clippy::cast_precision_loss)]
    pub fn position(&self, size: Vec2, screen: Vec2) -> Vec2 {
        let (across, down) = (self.horizontal.into(), self.vertical.into());
        Vec2::new(
            Anchor::position(across, self.horizontal_offset as f32, size.x, screen.x),
            Anchor::position(down, self.vertical_offset as f32, size.y, screen.y),
        )
    }
}

/// An element that is held with the mouse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    /// From the mouse to the middle of the element.
    offset: Vec2,
    size: Vec2,
    layer: u32,
}

/// Where a held element is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    pub placement: Placement,
    /// The third of the screen the mouse is in, across and down. It decides the anchors.
    pub zone: [usize; 2],
    /// The lines the element sticks to: one from top to bottom, one from left to right.
    pub guides: [Option<f32>; 2],
    /// The elements these belong to.
    pub references: [Option<usize>; 2],
}

/// How an element sticks to something else along an axis.
#[derive(Clone, Copy)]
struct Snap {
    middle: f32,
    guide: f32,
    reference: Option<usize>,
}

impl Grab {
    /// Takes the element at `place`. It will be on this `layer`.
    pub fn new(mouse: Vec2, place: Rect, layer: u32) -> Self {
        Self {
            offset: place.position + place.size / 2.0 - mouse,
            size: place.size,
            layer,
        }
    }

    /// Follows the mouse. Unless it is `free`, the element sticks to the middle of the
    /// screen and to the `others`, or else to a grid.
    pub fn moved(&self, mouse: Vec2, screen: Vec2, others: &[Rect], free: bool) -> Moved {
        let axis = |axis: usize| {
            let (size, screen) = (self.size[axis], screen[axis]);
            let zone = match mouse[axis] {
                at if at < screen / 3.0 => 0,
                at if at > screen * 2.0 / 3.0 => 2,
                _ => 1,
            };
            let anchor = [Anchor::Start, Anchor::CenterTranslated, Anchor::End][zone];
            let middle = mouse[axis] + self.offset[axis];
            let others = others
                .iter()
                .map(|other| (other.position[axis], other.size[axis]));
            let snap = (!free)
                .then(|| find_snap(middle, size, screen, others))
                .flatten();
            let middle = snap.map_or(middle, |snap| snap.middle);
            let mut offset = anchor.offset(middle - size / 2.0, size, screen);
            if snap.is_none() && !free {
                offset = (offset / GRID).round() * GRID;
            }
            // It stays on the screen.
            let room = (screen - size).max(0.0);
            let (least, most) = match anchor {
                Anchor::CenterTranslated => (-room / 2.0, room / 2.0),
                _ => (0.0, room),
            };
            #[allow(clippy::cast_possible_truncation)]
            let offset = offset.clamp(least, most).round() as i32;
            (zone, offset, snap)
        };
        let (across, down) = (axis(0), axis(1));
        let horizontal = [
            HorizontalAnchor::Left,
            HorizontalAnchor::CenterTranslated,
            HorizontalAnchor::Right,
        ];
        let vertical = [
            VerticalAnchor::Top,
            VerticalAnchor::CenterTranslated,
            VerticalAnchor::Bottom,
        ];
        Moved {
            placement: Placement {
                layer: self.layer,
                ..Placement::new(horizontal[across.0], across.1, vertical[down.0], down.1)
            },
            zone: [across.0, down.0],
            guides: [across.2, down.2].map(|snap| snap.map(|snap| snap.guide)),
            references: [across.2, down.2].map(|snap| snap.and_then(|snap| snap.reference)),
        }
    }
}

/// The closest of what is near enough: the edges and the middle of the others, and the
/// middle of the screen.
fn find_snap(
    middle: f32,
    size: f32,
    screen: f32,
    others: impl Iterator<Item = (f32, f32)>,
) -> Option<Snap> {
    let center = screen / 2.0;
    let mut closest = ((center - middle).abs() <= MAGNET).then_some(Snap {
        middle: center,
        guide: center,
        reference: None,
    });
    for (index, (start, length)) in others.enumerate() {
        for guide in [start, start + length / 2.0, start + length] {
            for own in [middle - size / 2.0, middle, middle + size / 2.0] {
                let snapped = middle + guide - own;
                let distance = (guide - own).abs();
                let is_inside = snapped - size / 2.0 >= 0.0 && snapped + size / 2.0 <= screen;
                let is_closer =
                    closest.is_none_or(|closest| distance < (closest.middle - middle).abs());
                if distance <= MAGNET && is_inside && is_closer {
                    closest = Some(Snap {
                        middle: snapped,
                        guide,
                        reference: Some(index),
                    });
                }
            }
        }
    }
    closest
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = Vec2::new(1920.0, 1080.0);
    const SIZE: Vec2 = Vec2::new(200.0, 100.0);

    /// Takes something by its middle and lets it go with the mouse at `to`.
    fn drag(to: Vec2, others: &[Rect], free: bool) -> (Moved, Vec2) {
        let place = Rect {
            position: Vec2::new(300.0, 300.0),
            size: SIZE,
        };
        let grab = Grab::new(Vec2::new(400.0, 350.0), place, 3);
        let moved = grab.moved(to, SCREEN, others, free);
        (moved, moved.placement.position(SIZE, SCREEN))
    }

    #[test]
    fn it_belongs_to_the_nearest_edges() {
        let (moved, position) = drag(Vec2::new(1700.0, 200.0), &[], true);
        assert_eq!(position, Vec2::new(1600.0, 150.0));
        let expected = Placement {
            layer: 3,
            ..Placement::new(HorizontalAnchor::Right, 120, VerticalAnchor::Top, 150)
        };
        assert_eq!(moved.placement, expected);
        // Never off the screen.
        let (_, position) = drag(Vec2::new(1919.0, 1079.0), &[], true);
        assert_eq!(position, SCREEN - SIZE);
    }

    #[test]
    fn it_sticks() {
        // To the grid.
        let (moved, position) = drag(Vec2::new(303.0, 202.0), &[], false);
        assert_eq!(position, Vec2::new(200.0, 150.0));
        assert_eq!(moved.guides, [None, None]);
        // To the middle of the screen.
        let (moved, position) = drag(Vec2::new(964.0, 202.0), &[], false);
        assert_eq!(position.x, 860.0);
        assert_eq!(moved.guides, [Some(960.0), None]);
        // To the right edge of something, with the left one.
        let other = Rect {
            position: Vec2::new(33.0, 700.0),
            size: Vec2::new(100.0, 40.0),
        };
        let (moved, position) = drag(Vec2::new(236.0, 202.0), &[other], false);
        assert_eq!(position.x, 133.0);
        assert_eq!(moved.references, [Some(0), None]);
        // But not if that is not wanted.
        let (_, position) = drag(Vec2::new(236.0, 202.0), &[other], true);
        assert_eq!(position, Vec2::new(136.0, 152.0));
    }
}
