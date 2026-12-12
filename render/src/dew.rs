//! Pendant drops are geometry so their silhouettes survive a side view.
use super::{Instance, MeshData, Vec3, Vertex};
use exact_game_render::exact_game::Mat4;
use glass_letters_logic::Glyph;

pub(crate) fn mesh() -> MeshData {
    let mut mesh = MeshData::default();
    let sides = 16;
    // Sample a teardrop of revolution, including the narrowing upper neck.
    let profile = [
        (-1.0, 0.0),
        (-0.92, 0.55),
        (-0.72, 0.88),
        (-0.45, 1.0),
        (-0.16, 0.94),
        (0.14, 0.77),
        (0.51, 0.52),
        (0.82, 0.30),
        (1.0, 0.0),
    ];
    for (i, &(y, r)) in profile.iter().enumerate() {
        let (ay, ar) = profile[i.saturating_sub(1)];
        let (by, br) = profile[(i + 1).min(profile.len() - 1)];
        for j in 0..sides {
            let (s, c) = (std::f32::consts::TAU * j as f32 / sides as f32).sin_cos();
            let normal = Vec3::new(c * (by - ay), (ar - br) / 1.8, s * (by - ay)).normalize();
            mesh.vertices
                .push(Vertex::new(Vec3::new(r * c, 1.8 * y, r * s), normal, 0.0));
            if i > 0 {
                let a = (i as u32 - 1) * sides + j;
                let b = (i as u32 - 1) * sides + (j + 1) % sides;
                if i > 1 {
                    mesh.indices.extend([a, a + sides, b]);
                }
                if i + 1 < profile.len() {
                    mesh.indices.extend([b, a + sides, b + sides]);
                }
            }
        }
    }
    mesh
}

pub(crate) fn append(glyph: Glyph, origin: Vec3, slot: usize, out: &mut Vec<Instance>) {
    // All four profiles have a straight left edge except Y, whose stem is recessed.
    let x = match glyph {
        Glyph::B => -1.51,
        Glyph::R => -1.56,
        Glyph::E => -1.41,
        Glyph::Y => -0.51,
    };
    for (i, (y, z, r)) in [
        (0.69, 0.33, 0.044),
        (-0.84, -0.12, 0.024),
        (-1.39, 0.26, 0.033),
    ]
    .into_iter()
    .enumerate()
    {
        if glyph == Glyph::Y && i == 0 {
            continue;
        }
        let y = y + 0.11 * ((slot * 5 + i) % 4) as f32;
        let center = origin + Vec3::new(x - r * 0.22, y, z);
        let mut drop = Instance::new(
            Mat4::from_translation(center) * Mat4::from_scale(Vec3::splat(r)),
            -1.0,
            r,
        );
        drop.z[3] = slot as f32;
        out.push(drop);
    }
}
