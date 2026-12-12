use exact_game_render::exact_game::Vec3;
use std::f32::consts::{PI, TAU};

use crate::{MeshData, Vertex};

pub(crate) fn blackberry() -> MeshData {
    let mut mesh = MeshData::default();
    let bands = [
        (-0.70, 0.23, 3, 0.14, 0.247),
        (-0.43, 0.49, 6, 0.43, 0.293),
        (-0.05, 0.57, 8, 0.08, 0.310),
        (0.35, 0.53, 7, 0.37, 0.298),
        (0.64, 0.34, 5, 0.12, 0.265),
        (0.73, 0.11, 2, 0.54, 0.220),
    ];
    // The receptacle closes the seams between adjoining drupelets.
    ellipsoid(
        &mut mesh,
        Vec3::ZERO,
        Vec3::new(0.53, 0.73, 0.53),
        [Vec3::X, Vec3::Y, Vec3::Z],
        0.04,
        None,
        (12, 8),
    );
    cluster(&mut mesh, &bands, 12, 8);
    mesh
}

pub(crate) fn raspberry() -> MeshData {
    let mut mesh = MeshData::default();
    let bands = [
        (-0.62, 0.14, 4, 0.22, 0.203),
        (-0.47, 0.35, 7, 0.52, 0.242),
        (-0.22, 0.52, 9, 0.16, 0.258),
        (0.06, 0.62, 10, 0.48, 0.251),
        (0.37, 0.64, 10, 0.02, 0.255),
        (0.59, 0.55, 9, 0.49, 0.212),
    ];
    // A continuous cupped wall opens at the stem end. The inner profile has
    // its own lit normals and collapses into the basin, deep inside the fruit.
    let cup = [
        (-0.72, 0.0),
        (-0.62, 0.22),
        (-0.44, 0.46),
        (-0.15, 0.61),
        (0.19, 0.67),
        (0.52, 0.65),
        (0.69, 0.56),
        (0.66, 0.48),
        (0.49, 0.42),
        (0.22, 0.36),
        (-0.06, 0.23),
        (-0.20, 0.08),
        (-0.21, 0.0),
    ];
    cup_mesh(&mut mesh, &cup);
    cluster(&mut mesh, &bands, 10, 7);
    mesh
}

fn cluster(mesh: &mut MeshData, bands: &[(f32, f32, u32, f32, f32)], sides: u32, steps: u32) {
    for (band, &(height, radius, count, phase, size)) in bands.iter().enumerate() {
        for drupe in 0..count {
            let seed = (band as u32 + 3) * 127 + drupe * 73;
            let noise = |salt| hash(seed + salt);
            let phase_jitter = (noise(5) - 0.5) * 0.36;
            let angle = TAU * (drupe as f32 + phase + phase_jitter) / count as f32;
            let radial = radius * (0.92 + 0.16 * noise(11));
            let (sin, cos) = angle.sin_cos();
            let center = Vec3::new(cos * radial, height + (noise(7) - 0.5) * 0.11, sin * radial);
            let size = size * (0.88 + 0.23 * noise(17));
            let dimensions = size
                * Vec3::new(
                    0.89 + 0.22 * noise(19),
                    0.89 + 0.27 * noise(23),
                    1.01 + 0.24 * noise(31),
                );
            let radial_axis = Vec3::new(cos, 0.0, sin);
            let tangent = Vec3::new(-sin, 0.0, cos);
            let pitch = 0.50 * height + (noise(37) - 0.5) * 0.29;
            let (pitch_sin, pitch_cos) = pitch.sin_cos();
            let outward = radial_axis * pitch_cos + Vec3::Y * pitch_sin;
            let upright = Vec3::Y * pitch_cos - radial_axis * pitch_sin;
            let lean = (noise(41) - 0.5) * 0.48;
            let (lean_sin, lean_cos) = lean.sin_cos();
            let frame = [
                outward,
                upright * lean_cos + tangent * lean_sin,
                tangent * lean_cos - upright * lean_sin,
            ];
            let shoulder = ((height - 0.36) / 0.30).clamp(0.0, 1.0);
            ellipsoid(
                mesh,
                center,
                dimensions,
                frame,
                0.32 + 0.68 * noise(29),
                Some(shoulder),
                (sides, steps),
            );
        }
    }
}

fn hash(value: u32) -> f32 {
    let mut hash = value.wrapping_mul(0x9e37_79b9);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x85eb_ca6b);
    (hash >> 16) as f32 / 65535.0
}

fn ellipsoid(
    mesh: &mut MeshData,
    center: Vec3,
    radius: Vec3,
    frame: [Vec3; 3],
    shade: f32,
    shoulder: Option<f32>,
    (sides, steps): (u32, u32),
) {
    let base = mesh.vertices.len() as u32;
    let rotate = |v: Vec3| frame[0] * v.x + frame[1] * v.y + frame[2] * v.z;
    for ring in 0..=steps {
        let (width, height) = (PI * ring as f32 / steps as f32).sin_cos();
        for side in 0..sides {
            let (sin, cos) = (TAU * side as f32 / sides as f32).sin_cos();
            let radial = Vec3::new(cos * width, height, sin * width);
            let mut surface = radial;
            let mut normal = radial / radius;
            if shoulder.is_some() {
                // Flatten the part of each lobe that meets its neighbors. The
                // inverse deformation derivative gives the surface normal.
                let compression = 0.115 * (1.0 - 0.48 * radial.x);
                surface.z *= 1.0 - compression * radial.z * radial.z;
                normal.z /= 1.0 - 3.0 * compression * radial.z * radial.z;
                normal.x -= (radius.z / radius.x) * (0.115 * 0.48) * radial.z.powi(3) * normal.z;
            }
            let mut vertex = Vertex::new(
                center + rotate(surface * radius),
                rotate(normal).normalize(),
                shade,
            );
            if let Some(shoulder) = shoulder {
                vertex.skin = [0.5 + 0.5 * radial.x, -shoulder * (0.64 + 0.36 * radial.y)];
            }
            mesh.vertices.push(vertex);
        }
    }
    for ring in 0..steps {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let upper = base + ring * sides;
            let lower = upper + sides;
            if ring > 0 {
                mesh.indices
                    .extend([upper + side, upper + next, lower + side]);
            }
            if ring + 1 < steps {
                mesh.indices
                    .extend([upper + next, lower + next, lower + side]);
            }
        }
    }
}

fn cup_mesh(mesh: &mut MeshData, profile: &[(f32, f32)]) {
    let sides = 26u32;
    let base = mesh.vertices.len() as u32;
    for (ring, &(height, radius)) in profile.iter().enumerate() {
        let before = ring.saturating_sub(1);
        let after = (ring + 1).min(profile.len() - 1);
        for side in 0..sides {
            let angle = TAU * side as f32 / sides as f32;
            let point = cup_point(profile, ring, angle);
            let normal = if radius == 0.0 {
                if ring == 0 {
                    -Vec3::Y
                } else {
                    Vec3::Y
                }
            } else {
                let along_profile =
                    cup_point(profile, after, angle) - cup_point(profile, before, angle);
                let along_ring =
                    cup_point(profile, ring, angle + 0.01) - cup_point(profile, ring, angle - 0.01);
                along_profile.cross(along_ring).normalize()
            };
            let shade = 0.29 + 0.08 * (angle * 7.0 + height * 8.0).sin();
            let mut vertex = Vertex::new(point, normal, shade);
            vertex.skin = if ring >= 6 {
                [0.20, 1.0 + ((0.69 - height) / 0.90).clamp(0.0, 1.0)]
            } else {
                [0.14, 0.0]
            };
            mesh.vertices.push(vertex);
        }
    }
    for ring in 0..profile.len() as u32 - 1 {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let lower = base + ring * sides;
            let upper = lower + sides;
            if ring > 0 {
                mesh.indices
                    .extend([lower + side, upper + side, lower + next]);
            }
            if ring + 2 < profile.len() as u32 {
                mesh.indices
                    .extend([lower + next, upper + side, upper + next]);
            }
        }
    }
}

fn cup_point(profile: &[(f32, f32)], ring: usize, angle: f32) -> Vec3 {
    let (height, radius) = profile[ring];
    let (sin, cos) = angle.sin_cos();
    let width = radius
        * (1.0 + 0.025 * (angle * 9.0 + height * 3.0).cos() + 0.020 * (angle * 5.0 - 0.6).sin());
    let lip = ((height - 0.44) / 0.25).clamp(0.0, 1.0);
    let rim_height = height + lip * (0.021 * (angle * 9.0).cos() + 0.014 * (angle * 5.0).sin());
    Vec3::new(cos * width, rim_height, sin * width)
}
