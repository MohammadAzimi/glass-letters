use exact_game_render::exact_game::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

use crate::{MeshData, Vertex};

pub(crate) fn blackberry() -> MeshData {
    let mut mesh = MeshData::default();
    let bands = [
        (-0.77, 0.18, 3, 0.10, 0.250),
        (-0.50, 0.47, 7, 0.42, 0.284),
        (-0.10, 0.59, 9, 0.08, 0.296),
        (0.32, 0.55, 8, 0.36, 0.290),
        (0.64, 0.37, 6, 0.12, 0.267),
        (0.77, 0.13, 3, 0.54, 0.216),
    ];
    // The receptacle closes the seams between adjoining drupelets.
    ellipsoid(
        &mut mesh,
        Vec3::ZERO,
        Vec3::new(0.55, 0.78, 0.55),
        0.04,
        12,
        8,
    );
    cluster(&mut mesh, &bands);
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
        (0.59, 0.55, 9, 0.49, 0.222),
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
        (0.66, 0.53),
        (0.65, 0.43),
        (0.50, 0.37),
        (0.22, 0.34),
        (-0.06, 0.23),
        (-0.20, 0.08),
        (-0.21, 0.0),
    ];
    cup_mesh(&mut mesh, &cup);
    cluster(&mut mesh, &bands);
    mesh
}

fn cluster(mesh: &mut MeshData, bands: &[(f32, f32, u32, f32, f32)]) {
    for (band, &(height, radius, count, phase, size)) in bands.iter().enumerate() {
        for drupe in 0..count {
            let seed = (band as u32 + 3) * 127 + drupe * 73;
            let noise = |salt| hash(seed + salt);
            let phase_jitter = (noise(5) - 0.5) * 0.23;
            let angle = TAU * (drupe as f32 + phase + phase_jitter) / count as f32;
            let radial = radius * (0.94 + 0.12 * noise(11));
            let (sin, cos) = angle.sin_cos();
            let center = Vec3::new(
                cos * radial,
                height + (noise(7) - 0.5) * 0.075,
                sin * radial,
            );
            let size = size * (0.89 + 0.20 * noise(17));
            let dimensions = Vec3::new(size, size * (0.94 + 0.20 * noise(23)), size * 0.98);
            ellipsoid(mesh, center, dimensions, 0.32 + 0.68 * noise(29), 8, 5);
        }
    }
}

fn hash(value: u32) -> f32 {
    let mut hash = value.wrapping_mul(0x9e37_79b9);
    hash = (hash ^ (hash >> 15)).wrapping_mul(0x85eb_ca6b);
    (hash >> 16) as f32 / 65535.0
}

fn ellipsoid(mesh: &mut MeshData, center: Vec3, radius: Vec3, shade: f32, sides: u32, steps: u32) {
    let base = mesh.vertices.len() as u32;
    for ring in 0..=steps {
        let (width, height) = (PI * ring as f32 / steps as f32).sin_cos();
        for side in 0..sides {
            let (sin, cos) = (TAU * side as f32 / sides as f32).sin_cos();
            let radial = Vec3::new(cos * width, height, sin * width);
            mesh.vertices.push(Vertex::new(
                center + radial * radius,
                (radial / radius).normalize(),
                shade,
            ));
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
        let before = profile[ring.saturating_sub(1)];
        let after = profile[(ring + 1).min(profile.len() - 1)];
        let slope = Vec2::new(after.0 - before.0, before.1 - after.1).normalize();
        for side in 0..sides {
            let angle = TAU * side as f32 / sides as f32;
            let (sin, cos) = angle.sin_cos();
            let irregular = radius * (1.0 + 0.034 * (angle * 9.0 + ring as f32 * 0.38).cos());
            mesh.vertices.push(Vertex::new(
                Vec3::new(cos * irregular, height, sin * irregular),
                Vec3::new(cos * slope.x, slope.y, sin * slope.x).normalize(),
                if ring > 6 {
                    0.08 + 0.10 * (angle * 13.0).sin().abs()
                } else {
                    0.25
                },
            ));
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
