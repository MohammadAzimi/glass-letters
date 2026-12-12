use std::collections::BTreeMap;
use std::sync::OnceLock;

use exact_game::{Data, Vec2, Vec3};

pub const HEIGHT: f32 = 4.12;
pub const FLOOR: f32 = -HEIGHT * 0.5;
pub const HALF_DEPTH: f32 = 0.58;
pub const WALL: f32 = 0.087;
const OUTER_BEVEL: f32 = 0.105;
const INNER_BEVEL: f32 = 0.055;
const EPS: f32 = 0.00001;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Data)]
pub enum Glyph {
    B,
    #[default]
    E,
    R,
    Y,
}

impl Glyph {
    pub fn width(self) -> f32 {
        match self {
            Self::B => 3.04,
            Self::E => 2.82,
            Self::R => 3.19,
            Self::Y => 3.43,
        }
    }
}

/// Reusable, centered layout of supported glyphs on one baseline.
#[derive(Clone, Copy)]
pub struct WordSpec<'a> {
    glyphs: &'a [Glyph],
    tracking: f32,
}

impl<'a> WordSpec<'a> {
    pub const LETTER_E: WordSpec<'static> = WordSpec {
        glyphs: &[Glyph::E],
        tracking: 0.23,
    };
    pub const BERRY: WordSpec<'static> = WordSpec {
        glyphs: &[Glyph::B, Glyph::E, Glyph::R, Glyph::R, Glyph::Y],
        tracking: 0.23,
    };

    /// Each letter uses two collision-layer bits, for at most 16 slots.
    pub fn new(glyphs: &'a [Glyph], tracking: f32) -> Option<Self> {
        (1..=16)
            .contains(&glyphs.len())
            .then_some(())
            .filter(|_| tracking.is_finite() && tracking >= 0.0)
            .map(|()| Self { glyphs, tracking })
    }

    /// The glyph and horizontal center of each slot, in reading order.
    pub fn layout(self) -> impl Iterator<Item = (Glyph, f32)> + 'a {
        let width = self.glyphs.iter().map(|g| g.width()).sum::<f32>()
            + self.tracking * (self.glyphs.len() - 1) as f32;
        self.glyphs
            .iter()
            .copied()
            .scan(-0.5 * width, move |left, glyph| {
                let center = *left + glyph.width() * 0.5;
                *left += glyph.width() + self.tracking;
                Some((glyph, center))
            })
    }
}

#[derive(Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    fn vertex(&mut self, p: Vec3, n: Vec3) -> u32 {
        let i = self.positions.len() as u32;
        self.positions.push(p.to_array());
        self.normals.push(n.to_array());
        i
    }

    fn triangle(&mut self, a: u32, b: u32, c: u32, flip: bool) {
        let [pa, pb, pc] = [a, b, c].map(|i| Vec3::from_array(self.positions[i as usize]));
        if (pb - pa).cross(pc - pa).length_squared() <= EPS * EPS * EPS * EPS {
            return;
        }
        self.indices
            .extend(if flip { [a, c, b] } else { [a, b, c] });
    }

    fn append(&mut self, other: &Self) {
        let offset = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices
            .extend(other.indices.iter().map(|&i| i + offset));
    }

    pub(crate) fn collider(&self) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut positions = Vec::<Vec3>::new();
        let mut known = BTreeMap::<[i32; 3], u32>::new();
        let remap: Vec<_> = self
            .positions
            .iter()
            .map(|&p| {
                let key = p.map(|x| (x / EPS).round() as i32);
                let point = Vec3::from_array(p);
                if let Some(&v) = known.get(&key) {
                    return v;
                }
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            let nearby = [key[0] + dx, key[1] + dy, key[2] + dz];
                            if let Some(&v) = known.get(&nearby) {
                                if positions[v as usize].distance_squared(point) < EPS * EPS {
                                    return v;
                                }
                            }
                        }
                    }
                }
                let v = positions.len() as u32;
                positions.push(point);
                known.insert(key, v);
                v
            })
            .collect();

        let faces = self
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|face| {
                let [a, b, c] = [face[0], face[1], face[2]].map(|i| remap[i as usize]);
                (a != b && b != c && c != a).then_some([a, b, c])
            })
            .collect();
        (positions, faces)
    }

    pub(crate) fn ray(&self, origin: Vec3, direction: Vec3) -> Option<(f32, Vec3)> {
        self.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|face| {
                let [a, b, c] = [face[0], face[1], face[2]]
                    .map(|i| Vec3::from_array(self.positions[i as usize]));
                let ab = b - a;
                let ac = c - a;
                let cross = direction.cross(ac);
                let denominator = ab.dot(cross);
                if denominator.abs() < EPS {
                    return None;
                }
                let inverse = denominator.recip();
                let offset = origin - a;
                let u = offset.dot(cross) * inverse;
                let v = direction.dot(offset.cross(ab)) * inverse;
                let t = ac.dot(offset.cross(ab)) * inverse;
                (t > EPS && u >= -EPS && v >= -EPS && u + v <= 1.0 + EPS)
                    .then(|| (t, ab.cross(ac).normalize_or_zero()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

pub struct GlyphGeometry {
    pub glass: Mesh,
    pub cavity: Mesh,
    outer: Mesh,
    face: Vec<Vec<Vec2>>,
    middle: Vec<Vec<Vec2>>,
}

impl GlyphGeometry {
    /// Use the full inner profile when the sphere stays between the bevels.
    /// A sphere that reaches an end cap must also clear the narrower face.
    pub fn contains(&self, center: Vec3, radius: f32) -> bool {
        let p = center.truncate();
        let depth = center.z.abs() + radius;
        let rings = if depth <= HALF_DEPTH - WALL - INNER_BEVEL + EPS {
            &self.middle
        } else {
            &self.face
        };
        depth <= HALF_DEPTH - WALL + EPS
            && rings.iter().filter(|ring| inside(p, ring)).count() % 2 == 1
            && rings.iter().all(|ring| {
                edges(ring).all(|(a, b)| {
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                    p.distance_squared(a + t * ab) + EPS >= radius * radius
                })
            })
    }

    /// Distance to the nearest side or cap of the extruded inner profile.
    /// Used for soft contact lighting. The small inner fillet is approximated.
    pub fn cavity_clearance(&self, center: Vec3) -> f32 {
        let p = center.truncate();
        let cap = (HALF_DEPTH - WALL - center.z.abs()).max(0.0);
        let mut d2 = cap * cap;
        for ring in &self.middle {
            for (a, b) in edges(ring) {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
                d2 = d2.min(p.distance_squared(a + t * ab));
            }
        }
        exact_game::math::sqrt(d2)
    }

    pub(crate) fn hit_glass(&self, origin: Vec3, direction: Vec3) -> Option<(f32, Vec3)> {
        self.outer.ray(origin, direction)
    }
}

pub fn glyph_geometry(glyph: Glyph) -> &'static GlyphGeometry {
    static GEOMETRY: OnceLock<[GlyphGeometry; 4]> = OnceLock::new();
    &GEOMETRY.get_or_init(|| [Glyph::B, Glyph::E, Glyph::R, Glyph::Y].map(build))[glyph as usize]
}

fn build(glyph: Glyph) -> GlyphGeometry {
    let path = profile(glyph);
    let outer = sweep(&path, HALF_DEPTH, 0.0, OUTER_BEVEL, false);
    let cavity = sweep(&path, HALF_DEPTH - WALL, WALL, INNER_BEVEL, true);
    let face = path
        .iter()
        .map(|ring| rounded(ring, WALL + INNER_BEVEL))
        .collect();
    let middle = path.iter().map(|ring| rounded(ring, WALL)).collect();
    let mut glass = Mesh::default();
    glass.append(&outer);
    glass.append(&cavity);
    GlyphGeometry {
        glass,
        cavity,
        outer,
        face,
        middle,
    }
}

fn edges(p: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn inside(p: Vec2, ring: &[Vec2]) -> bool {
    edges(ring)
        .filter(|&(a, b)| (a.y > p.y) != (b.y > p.y) && x_at(a, b, p.y) > p.x)
        .count()
        % 2
        == 1
}

fn area(ring: &[Vec2]) -> f32 {
    edges(ring).map(|(a, b)| a.perp_dot(b)).sum::<f32>() * 0.5
}

fn profile(glyph: Glyph) -> Vec<Vec<Vec2>> {
    let v = Vec2::new;
    let mut rings = match glyph {
        Glyph::E => vec![vec![
            v(-1.41, -2.06),
            v(1.41, -2.06),
            v(1.41, -1.10),
            v(-0.23, -1.10),
            v(-0.23, -0.41),
            v(1.03, -0.41),
            v(1.03, 0.40),
            v(-0.23, 0.40),
            v(-0.23, 1.10),
            v(1.39, 1.10),
            v(1.39, 2.06),
            v(-1.41, 2.06),
        ]],
        Glyph::B => {
            let mut outer = vec![v(-1.51, -2.06), v(0.19, -2.06)];
            curve(&mut outer, v(1.15, -2.06), v(1.53, -1.66), v(1.53, -0.96));
            curve(&mut outer, v(1.53, -0.41), v(1.30, -0.10), v(0.92, 0.06));
            curve(&mut outer, v(1.25, 0.23), v(1.40, 0.54), v(1.40, 0.98));
            curve(&mut outer, v(1.40, 1.67), v(1.05, 2.06), v(0.14, 2.06));
            outer.push(v(-1.51, 2.06));
            vec![
                outer,
                counter(-0.60, 0.59, -1.29, -0.53),
                counter(-0.60, 0.50, 0.49, 1.28),
            ]
        }
        Glyph::R => {
            let mut outer = vec![
                v(-1.56, -2.06),
                v(-0.57, -2.06),
                v(-0.57, -0.43),
                v(-0.06, -0.43),
                v(0.71, -2.06),
                v(1.63, -2.06),
                v(0.71, -0.27),
            ];
            curve(&mut outer, v(1.23, -0.07), v(1.48, 0.33), v(1.48, 0.88));
            curve(&mut outer, v(1.48, 1.66), v(0.91, 2.06), v(0.20, 2.06));
            outer.push(v(-1.56, 2.06));
            vec![outer, counter(-0.57, 0.60, 0.38, 1.28)]
        }
        Glyph::Y => vec![vec![
            v(-0.51, -2.06),
            v(0.51, -2.06),
            v(0.51, -0.32),
            v(1.715, 2.06),
            v(0.69, 2.06),
            v(0.00, 0.61),
            v(-0.69, 2.06),
            v(-1.715, 2.06),
            v(-0.51, -0.32),
        ]],
    };
    for (i, ring) in rings.iter_mut().enumerate() {
        if (area(ring) > 0.0) != (i == 0) {
            ring.reverse();
        }
    }
    rings
}

fn rounded(source: &[Vec2], offset: f32) -> Vec<Vec2> {
    let p = inset(source, offset);
    let radius: f32 = 0.15;
    let mut ring = Vec::new();
    for (i, &b) in p.iter().enumerate() {
        let a = p[(i + p.len() - 1) % p.len()];
        let c = p[(i + 1) % p.len()];
        let previous = a - b;
        let next = c - b;
        let from = source[(i + source.len() - 1) % source.len()] - source[i];
        let to = source[(i + 1) % source.len()] - source[i];
        if from.normalize().dot(to.normalize()) < -0.83 {
            ring.push(b);
            continue;
        }
        let start = b + previous.normalize() * radius.min(previous.length() * 0.32);
        let end = b + next.normalize() * radius.min(next.length() * 0.32);
        for j in 0..=4 {
            let t = j as f32 * 0.25;
            ring.push(start.lerp(b, t).lerp(b.lerp(end, t), t));
        }
    }
    ring
}

fn curve(p: &mut Vec<Vec2>, b: Vec2, c: Vec2, d: Vec2) {
    let a = *p.last().unwrap();
    for i in 1..=12 {
        let t = i as f32 / 12.0;
        p.push(
            a.lerp(b, t)
                .lerp(b.lerp(c, t), t)
                .lerp(b.lerp(c, t).lerp(c.lerp(d, t), t), t),
        );
    }
}

fn counter(x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<Vec2> {
    let v = Vec2::new;
    let shoulder = x1 - 0.39;
    let middle = (y0 + y1) * 0.5;
    let mut p = vec![v(x0, y0), v(shoulder, y0)];
    curve(
        &mut p,
        v(x1 - 0.12, y0),
        v(x1, middle - 0.18),
        v(x1, middle),
    );
    curve(
        &mut p,
        v(x1, middle + 0.18),
        v(x1 - 0.12, y1),
        v(shoulder, y1),
    );
    p.push(v(x0, y1));
    p
}

fn left(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}

fn inset(ring: &[Vec2], distance: f32) -> Vec<Vec2> {
    ring.iter()
        .enumerate()
        .map(|(i, &b)| {
            let a = ring[(i + ring.len() - 1) % ring.len()];
            let c = ring[(i + 1) % ring.len()];
            let u = left((b - a).normalize());
            let v = left((c - b).normalize());
            b + (u + v) * distance / (1.0 + u.dot(v)).max(0.10)
        })
        .collect()
}

fn x_at(a: Vec2, b: Vec2, y: f32) -> f32 {
    if y == a.y {
        a.x
    } else if y == b.y {
        b.x
    } else {
        a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y))
    }
}

fn levels(p: &[Vec<Vec2>]) -> Vec<f32> {
    let mut heights: Vec<_> = p.iter().flatten().map(|v| v.y).collect();
    heights.sort_by(f32::total_cmp);
    heights.dedup_by(|a, b| (*a - *b).abs() < EPS);
    heights
}

/// Cap triangles are split at every contour height. The matching edge splits
/// carry through the bevel rings so the cavity is a single watertight surface.
fn sweep(path: &[Vec<Vec2>], depth: f32, offset: f32, bevel: f32, inward: bool) -> Mesh {
    const BEVEL_STEPS: usize = 4;
    let cap: Vec<_> = path.iter().map(|r| rounded(r, offset + bevel)).collect();
    let heights = levels(&cap);
    let mut mesh = Mesh::default();
    cap_faces(&mut mesh, &cap, &heights, -depth, inward);
    cap_faces(&mut mesh, &cap, &heights, depth, inward);

    for (contour, face) in path.iter().zip(cap.iter()) {
        let smoothing = rounded(contour, offset);
        // Each (angle, side) selects a point on the lower or upper roundover.
        let rings: Vec<_> = (0..=BEVEL_STEPS)
            .rev()
            .map(|k| (k, -1.0))
            .chain((0..=BEVEL_STEPS).map(|k| (k, 1.0)))
            .map(|(k, side)| {
                let theta = k as f32 * std::f32::consts::FRAC_PI_2 / BEVEL_STEPS as f32;
                let (sine, cosine) = exact_game::math::sin_cos(theta);
                let z = side * (depth - bevel + bevel * sine);
                (
                    rounded(contour, offset + bevel * (1.0 - cosine)),
                    z,
                    cosine,
                    side * sine,
                )
            })
            .collect();

        for (i, (a, b)) in edges(face).enumerate() {
            let next = (i + 1) % face.len();
            let mut splits: Vec<_> = heights
                .iter()
                .copied()
                .filter(|&y| y > a.y.min(b.y) + EPS && y < a.y.max(b.y) - EPS)
                .map(|y| (y - a.y) / (b.y - a.y))
                .collect();
            splits.push(0.0);
            splits.push(1.0);
            splits.sort_by(f32::total_cmp);
            let outward = |j: usize| {
                let before = smoothing[(j + smoothing.len() - 1) % smoothing.len()];
                let at = smoothing[j];
                let after = smoothing[(j + 1) % smoothing.len()];
                -(left((at - before).normalize()) + left((after - at).normalize())).normalize()
            };
            let n0 = outward(i);
            let n1 = outward(next);
            for edge in splits.windows(2) {
                let mut last: Option<[u32; 2]> = None;
                for (points, z, horizontal, vertical) in &rings {
                    let band = [edge[0], edge[1]].map(|t| {
                        let p = points[i].lerp(points[next], t).extend(*z);
                        let normal = (n0.lerp(n1, t).normalize() * *horizontal).extend(*vertical);
                        mesh.vertex(p, if inward { -normal } else { normal })
                    });
                    if let Some([a, b]) = last {
                        let [c, d] = band;
                        mesh.triangle(a, b, d, inward);
                        mesh.triangle(a, d, c, inward);
                    }
                    last = Some(band);
                }
            }
        }
    }
    mesh
}

fn cap_faces(mesh: &mut Mesh, cap: &[Vec<Vec2>], heights: &[f32], z: f32, inward: bool) {
    let borders: Vec<_> = cap.iter().flat_map(|p| edges(p)).collect();
    let flip = (z < 0.0) ^ inward;
    let normal = if flip { -Vec3::Z } else { Vec3::Z };
    let intersections = |y: f32| {
        let mut row = Vec::new();
        for &(a, b) in &borders {
            if (a.y - b.y).abs() <= EPS {
                if (y - a.y).abs() <= EPS {
                    row.extend([a.x, b.x]);
                }
            } else if y >= a.y.min(b.y) - EPS && y <= a.y.max(b.y) + EPS {
                row.push(x_at(a, b, y.clamp(a.y.min(b.y), a.y.max(b.y))));
            }
        }
        row.sort_by(f32::total_cmp);
        row.dedup_by(|a, b| (*a - *b).abs() < EPS);
        row
    };

    let rows: Vec<_> = heights.iter().copied().map(intersections).collect();
    for (slab, ys) in heights.windows(2).enumerate() {
        let [lo, hi] = [ys[0], ys[1]];
        let mid = (lo + hi) * 0.5;
        let mut sides = Vec::new();
        for &(a, b) in &borders {
            if (a.y > mid) != (b.y > mid) {
                sides.push((x_at(a, b, mid), a, b));
            }
        }
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in sides.as_chunks::<2>().0 {
            let [(_, a, b), (_, c, d)] = [pair[0], pair[1]];
            let interval = |y| [x_at(a, b, y), x_at(c, d, y)];
            let bottom = interval(lo);
            let top = interval(hi);
            let face_row = |bounds: [f32; 2], index: usize| {
                let mut x = vec![bounds[0]];
                x.extend(
                    rows[index]
                        .iter()
                        .copied()
                        .filter(|v| *v > bounds[0] + EPS && *v < bounds[1] - EPS),
                );
                if bounds[1] - bounds[0] > EPS {
                    x.push(bounds[1]);
                }
                x
            };
            let center = mesh.vertex(Vec3::new((pair[0].0 + pair[1].0) * 0.5, mid, z), normal);
            let face: Vec<_> = face_row(bottom, slab)
                .into_iter()
                .map(|x| Vec2::new(x, lo))
                .chain(
                    face_row(top, slab + 1)
                        .into_iter()
                        .rev()
                        .map(|x| Vec2::new(x, hi)),
                )
                .map(|p| mesh.vertex(p.extend(z), normal))
                .collect();
            for i in 0..face.len() {
                mesh.triangle(center, face[i], face[(i + 1) % face.len()], flip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_surfaces_are_closed_and_consistently_wound() {
        for glyph in [Glyph::B, Glyph::E, Glyph::R, Glyph::Y] {
            let g = glyph_geometry(glyph);
            for (name, mesh) in [("outer", &g.outer), ("cavity", &g.cavity)] {
                let (vertices, triangles) = mesh.collider();
                let mut incidence = BTreeMap::<_, (u32, i32)>::new();
                for [i, j, k] in triangles {
                    for (a, b) in [(i, j), (j, k), (k, i)] {
                        let edge = incidence.entry((a.min(b), a.max(b))).or_default();
                        edge.0 += 1;
                        edge.1 += if a < b { 1 } else { -1 };
                    }
                }
                let boundaries: Vec<_> = incidence
                    .into_iter()
                    .filter(|(_, pair)| *pair != (2, 0))
                    .map(|((a, b), pair)| (vertices[a as usize], vertices[b as usize], pair))
                    .collect();
                assert!(
                    boundaries.is_empty(),
                    "{glyph:?} {name} has {} misconnected edges, first: {:?}",
                    boundaries.len(),
                    &boundaries[..boundaries.len().min(12)]
                );
            }
        }
    }
}
