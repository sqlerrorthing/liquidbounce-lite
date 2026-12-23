use glam::DVec3;

/// How far next to a face of a box a ray still hits it, as in the game.
const EPSILON: f64 = 1.0e-7;

/// A box along the axes of the world, like the hitbox of an entity; Minecraft's `AABB`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Aabb {
    /// The corner with the lowest coordinates.
    pub min: DVec3,
    /// The opposite corner.
    pub max: DVec3,
}

impl Aabb {
    pub const fn new(min: DVec3, max: DVec3) -> Self {
        Self { min, max }
    }

    pub fn center(&self) -> DVec3 {
        self.min.midpoint(self.max)
    }

    pub fn size(&self) -> DVec3 {
        self.max - self.min
    }

    pub fn translated(&self, by: DVec3) -> Self {
        Self::new(self.min + by, self.max + by)
    }

    /// Grown by `by` in every direction.
    pub fn inflated(&self, by: f64) -> Self {
        Self::new(self.min - by, self.max + by)
    }

    /// Stretched so that it covers itself and where it would be after `movement`.
    pub fn expanded_towards(&self, movement: DVec3) -> Self {
        Self::new(
            self.min + movement.min(DVec3::ZERO),
            self.max + movement.max(DVec3::ZERO),
        )
    }

    /// Whether `point` is in the box, or on one of the faces with the lowest coordinates.
    pub fn contains(&self, point: DVec3) -> bool {
        point.cmpge(self.min).all() && point.cmplt(self.max).all()
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.min.cmplt(other.max).all() && self.max.cmpgt(other.min).all()
    }

    /// The point of the box that is closest to `point`.
    pub fn nearest_point(&self, point: DVec3) -> DVec3 {
        point.clamp(self.min, self.max)
    }

    /// The square of how far `point` is from the box, 0 inside of it.
    pub fn distance_squared(&self, point: DVec3) -> f64 {
        point.distance_squared(self.nearest_point(point))
    }

    pub fn vertices(&self) -> [DVec3; 8] {
        std::array::from_fn(|index| {
            let mut vertex = self.min;
            for axis in 0..3 {
                if index & 1 << axis != 0 {
                    vertex[axis] = self.max[axis];
                }
            }
            vertex
        })
    }

    /// Its faces, as boxes without a width.
    pub fn faces(&self) -> [Self; 6] {
        std::array::from_fn(|index| {
            let axis = index / 2;
            let mut face = *self;
            if index % 2 == 0 {
                face.max[axis] = self.min[axis];
            } else {
                face.min[axis] = self.max[axis];
            }
            face
        })
    }

    /// Where the way from one point to another enters the box. `None` if it does not, also
    /// if it starts inside.
    pub fn clip(&self, from: DVec3, to: DVec3) -> Option<DVec3> {
        let way = to - from;
        let mut nearest = 1.0;
        let mut hits = false;
        for axis in 0..3 {
            let face = if way[axis] > EPSILON {
                self.min
            } else if way[axis] < -EPSILON {
                self.max
            } else {
                continue;
            };
            let part = (face[axis] - from[axis]) / way[axis];
            let point = from + way * part;
            let is_on_face = (0..3).filter(|other| *other != axis).all(|other| {
                self.min[other] - EPSILON < point[other] && point[other] < self.max[other] + EPSILON
            });
            if 0.0 < part && part < nearest && is_on_face {
                nearest = part;
                hits = true;
            }
        }
        hits.then(|| from + way * nearest)
    }

    /// The first point of the surface on the way from one point to another: where it enters
    /// the box, or leaves it if it starts inside.
    pub fn first_hit(&self, from: DVec3, to: DVec3) -> Option<DVec3> {
        if self.contains(from) {
            self.clip(to, from)
        } else {
            self.clip(from, to)
        }
    }

    /// Whether someone who looks in the direction `view` from `eyes` looks at the box, at
    /// most `range` away.
    pub fn is_hit_by_ray(&self, eyes: DVec3, view: DVec3, range: f64) -> bool {
        let (mut near, mut far) = (0.0_f64, range);
        for axis in 0..3 {
            if view[axis] == 0.0 {
                if eyes[axis] < self.min[axis] || eyes[axis] > self.max[axis] {
                    return false;
                }
                continue;
            }
            let a = (self.min[axis] - eyes[axis]) / view[axis];
            let b = (self.max[axis] - eyes[axis]) / view[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        near <= far
    }

    /// The cosine of the angle between `view` (of length 1) and the box, seen from `eyes`:
    /// 1 if that looks at the box. Compares like the angle, just the other way round.
    pub fn cos_to(&self, eyes: DVec3, view: DVec3) -> f64 {
        if self.is_hit_by_ray(eyes, view, f64::INFINITY) {
            return 1.0;
        }
        // The point that is closest to the view is on an edge then.
        let vertices = self.vertices();
        let edges = (0..3).flat_map(|axis| {
            let bit = 1 << axis;
            (0..8)
                .filter(move |index| index & bit == 0)
                .map(move |index| (vertices[index], vertices[index | bit]))
        });
        edges
            .map(|(from, to)| edge_cos(eyes, view, from, to))
            .fold(-1.0, f64::max)
    }
}

/// The largest cosine between `view` and the points of an edge, seen from `eyes`.
fn edge_cos(eyes: DVec3, view: DVec3, from: DVec3, to: DVec3) -> f64 {
    let start = from - eyes;
    let edge = to - from;
    let cos_at = |part: f64| {
        let point = start + edge * part;
        let length = point.length();
        if length == 0.0 {
            1.0
        } else {
            point.dot(view) / length
        }
    };
    let ends = cos_at(0.0).max(cos_at(1.0));
    // Where the derivative is 0, the quadratic part of which cancels out.
    let (a, b) = (start.dot(view), edge.dot(view));
    let (c, d, e) = (
        start.length_squared(),
        start.dot(edge),
        edge.length_squared(),
    );
    let part = (a * d - b * c) / (b * d - a * e);
    if part > 0.0 && part < 1.0 {
        ends.max(cos_at(part))
    } else {
        ends
    }
}

/// Points spread evenly over a box as someone at `eyes` sees it, about `count` of them.
/// `None` if the eyes are inside.
pub fn visible_points(eyes: DVec3, aabb: &Aabb, count: usize) -> Option<Vec<DVec3>> {
    if aabb.contains(eyes) {
        return None;
    }
    let normal = (aabb.center() - eyes).normalize_or_zero();
    if normal == DVec3::ZERO {
        return Some(Vec::new());
    }
    // A plane before the box, across the view.
    let vertices = aabb.vertices();
    let nearest = vertices
        .map(|vertex| (vertex - eyes).dot(normal))
        .into_iter()
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    let distance = nearest * 0.9;
    let origin = eyes + normal * distance;
    let side = DVec3::new(-normal.z, 0.0, normal.x).normalize_or(DVec3::Z);
    let up = side.cross(normal);

    // What the box covers of the plane.
    let (mut min, mut max) = ((0.0_f64, 0.0_f64), (0.0_f64, 0.0_f64));
    for vertex in vertices {
        let to_vertex = vertex - eyes;
        let on_plane = eyes + to_vertex * (distance / to_vertex.dot(normal)) - origin;
        if !on_plane.is_finite() {
            continue;
        }
        let (y, z) = (on_plane.dot(up), on_plane.dot(side));
        min = (min.0.min(y), min.1.min(z));
        max = (max.0.max(y), max.1.max(z));
    }
    let (height, width) = (max.0 - min.0, max.1 - min.1);
    let (rows, columns) = grid(height, width, count);
    let points = cell_centers(rows, columns).filter_map(|(row, column)| {
        let point = origin + up * (min.0 + height * row) + side * (min.1 + width * column);
        aabb.clip(eyes, point + (point - eyes) * 100.0)
    });
    Some(points.collect())
}

/// How many rows and columns of points divide an area evenly, at most `count` together.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn grid(height: f64, width: f64, count: usize) -> (usize, usize) {
    let is_flat = |length: f64| length * length < 1.0e-5;
    match (is_flat(height), is_flat(width)) {
        (false, false) => {
            let rows = (count as f64 * height / width).sqrt() as usize;
            let rows = rows.clamp(1, count);
            (rows, (count / rows).max(1))
        }
        (true, true) => (1, 1),
        (true, false) => (1, count),
        (false, true) => (count, 1),
    }
}

/// The centers of the cells of a grid in a square of the size 1, so none is on its border.
#[allow(clippy::cast_precision_loss)]
fn cell_centers(rows: usize, columns: usize) -> impl Iterator<Item = (f64, f64)> {
    (0..rows).flat_map(move |row| {
        (0..columns).map(move |column| {
            (
                (row as f64 + 0.5) / rows as f64,
                (column as f64 + 0.5) / columns as f64,
            )
        })
    })
}

/// Points all over a box: those that someone at `eyes` [sees](visible_points), or on every
/// face if the eyes are inside.
pub fn surface_points(eyes: DVec3, aabb: &Aabb) -> Vec<DVec3> {
    const SPACING: f64 = 0.1;
    const MAX_POINTS_PER_FACE: f64 = 100.0;

    if let Some(points) = visible_points(eyes, aabb, 256) {
        return points;
    }
    let mut points = Vec::new();
    for (index, face) in aabb.faces().iter().enumerate() {
        let size = face.size();
        let (a, b) = match index / 2 {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let spacing = SPACING.max((size[a] * size[b] / MAX_POINTS_PER_FACE).sqrt());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = |length: f64| ((length / spacing).ceil() as usize).max(1);
        for (along_a, along_b) in cell_centers(steps(size[a]), steps(size[b])) {
            let mut point = face.min;
            point[a] += size[a] * along_a;
            point[b] += size[b] * along_b;
            points.push(point);
        }
    }
    points
}
