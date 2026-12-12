//! World-space mutual shadowing for the two instanced berry meshes.
//! Cache per glyph so a camera orbit or a shake of one letter leaves the rest alone.
use super::{Instances, Vec3};
use glass_letters_logic::glyph::{glyph_geometry, Glyph};

pub(crate) const KEY: Vec3 = Vec3::new(0.6667, 0.5556, -0.4969);

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Fruit {
    pub center: Vec3,
    pub radius: f32,
    pub kind: usize,
    pub index: usize,
}

#[derive(Default)]
pub(crate) struct Neighborhood {
    pub next: Vec<Fruit>,
    previous: Vec<Fruit>,
    light: Vec<([f32; 4], [f32; 4])>,
    glyph: Option<Glyph>,
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Neighborhood {
    pub fn apply(&mut self, glyph: Glyph, batches: &mut [Instances; 2]) {
        if self.previous != self.next || self.glyph != Some(glyph) {
            self.glyph = Some(glyph);
            self.relight(glyph);
            std::mem::swap(&mut self.previous, &mut self.next);
        }
        for (f, &(visibility, bounce)) in self.previous.iter().zip(&self.light) {
            let item = &mut batches[f.kind].next[f.index];
            item.visibility = visibility;
            item.bounce = bounce;
        }
    }

    fn relight(&mut self, glyph: Glyph) {
        self.light.clear();
        // One-unit XY cells span the largest influence radius. The vessel is
        // only one unit deep, so a separate Z grid would not cull any work.
        let cell = |p: Vec3| {
            let x = (p.x + 2.0).floor().clamp(0.0, 3.0) as usize;
            let y = (p.y + 3.0).floor().clamp(0.0, 5.0) as usize;
            (x, y)
        };
        let mut heads = [usize::MAX; 24];
        let mut links = Vec::with_capacity(self.next.len());
        for (i, f) in self.next.iter().enumerate() {
            let (x, y) = cell(f.center);
            links.push(std::mem::replace(&mut heads[y * 4 + x], i));
        }
        let vessel = glyph_geometry(glyph);
        for (i, f) in self.next.iter().enumerate() {
            let (cx, cy) = cell(f.center);
            let mut toward = Vec3::ZERO;
            let mut tint = Vec3::ZERO;
            let mut key = 1.0;
            for y in cy.saturating_sub(1)..=(cy + 1).min(5) {
                for x in cx.saturating_sub(1)..=(cx + 1).min(3) {
                    let mut j = heads[y * 4 + x];
                    while j != usize::MAX {
                        let other = self.next[j];
                        let same = j == i;
                        j = links[j];
                        let delta = other.center - f.center;
                        let d2 = delta.length_squared();
                        let radius = f.radius + other.radius;
                        let range = radius * 1.62;
                        if same || d2 >= range * range || d2 < 1e-8 {
                            continue;
                        }
                        let distance = d2.sqrt();
                        let weight = ease((range - distance) / (radius * 0.67));
                        let direction = delta / distance;
                        let facing = direction.dot(KEY);
                        let overlap = ease((facing - 0.48) / 0.43);
                        key *= 1.0 - 0.69 * overlap * weight;
                        toward += direction * weight;
                        let dye = if other.kind == 1 {
                            Vec3::new(0.012, 0.0016, 0.0065)
                        } else {
                            Vec3::new(0.002, 0.0011, 0.005)
                        };
                        tint += dye * weight;
                    }
                }
            }
            let gap = vessel.cavity_clearance(f.center) - f.radius;
            let wall = 0.72 + 0.28 * ease(gap / (f.radius * 0.32));
            let occlusion = toward / (0.75 + toward.length());
            self.light.push((
                occlusion.extend(key.max(0.16)).to_array(),
                tint.min(Vec3::splat(0.03)).extend(wall).to_array(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contact_is_directional_and_fades_with_separation() {
        let berry = Fruit {
            center: Vec3::new(-0.88, 0.0, 0.0),
            radius: 0.20,
            kind: 1,
            index: 0,
        };
        let mut n = Neighborhood::default();
        n.next.push(berry);
        n.relight(Glyph::E);
        let alone = n.light[0];
        assert_eq!(alone.0, [0.0, 0.0, 0.0, 1.0]);
        n.next.push(Fruit {
            center: berry.center + KEY * 0.4,
            ..berry
        });
        n.relight(Glyph::E);
        let pair = n.light[0];
        assert!(pair.0[3] < 0.5 && pair.0[0] > 0.0 && pair.1[0] > 0.0);
        n.next.reverse();
        n.relight(Glyph::E);
        assert_eq!(n.light[1], pair);
        assert_eq!(n.light[0].0[3], 1.0);
        n.next[0].center += KEY;
        n.relight(Glyph::E);
        assert_eq!(n.light[1], alone);
    }
}
