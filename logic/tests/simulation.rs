use exact_game::{asset::SoundData, InputEvent, PointerPhase, Sim, Transform, Value, Vec2, Vec3};
use glass_letters_logic::{
    glyph::{glyph_geometry, Glyph, FLOOR, HALF_DEPTH},
    GlassArgs, GlassLetters, Presentation,
};

fn sim(word: bool) -> Sim<GlassLetters> {
    let stub = SoundData::encode(48_000, 1, &[0; 480]).unwrap();
    let mut sim = Sim::<GlassLetters>::with_assets(
        GlassArgs {
            berry: word,
            muted: true,
            ..GlassArgs::default()
        },
        |_| Ok::<_, String>(exact_game::bin::to_vec(&stub)),
    )
    .unwrap();
    sim.viewport(650.0, 800.0);
    sim
}

fn pointer(sim: &mut Sim<GlassLetters>, phase: PointerPhase, point: Vec2, time: f64) {
    sim.input(InputEvent::Pointer {
        id: 1,
        phase,
        x: point.x,
        y: point.y,
        dx: 0.0,
        dy: 0.0,
        buttons: u32::from(matches!(phase, PointerPhase::Down | PointerPhase::Move)),
        at_ms: time,
        player: 0,
    });
}

fn projected(sim: &Sim<GlassLetters>, p: Vec3) -> Vec2 {
    let pose = *sim.world().require::<Transform>("camera");
    let camera = *sim.world().require::<exact_game::Camera>("camera");
    let size = Vec2::new(650.0, 800.0);
    let p = camera
        .matrix(size)
        .project_point3(pose.rotation.inverse() * (p - pose.position));
    ((p.truncate() * Vec2::new(1.0, -1.0)) + Vec2::ONE) * size * 0.5
}

fn berry_positions(sim: &Sim<GlassLetters>, slot: u32) -> Vec<Vec3> {
    (0..)
        .map_while(|index| sim.local_position(&format!("berry-{slot}-{index}")))
        .collect()
}

fn greatest_movement(before: &[Vec3], after: &[Vec3]) -> f32 {
    assert_eq!(before.len(), after.len());
    before
        .iter()
        .zip(after)
        .fold(0.0, |distance, (a, b)| distance.max(a.distance(*b)))
}

#[test]
fn glyphs_keep_their_counters_and_depth() {
    for glyph in [Glyph::B, Glyph::E, Glyph::R, Glyph::Y] {
        let geometry = glyph_geometry(glyph);
        let mesh = &geometry.glass;
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert!(mesh.indices.len() > 900);
        assert!(mesh
            .indices
            .iter()
            .all(|i| (*i as usize) < mesh.positions.len()));
        assert!(mesh.positions.iter().flatten().all(|x| x.is_finite()));
        assert!(mesh
            .normals
            .iter()
            .all(|n| (Vec3::from_array(*n).length() - 1.0).abs() < 0.0001));
        assert!(mesh.positions.iter().any(|p| p[2] >= HALF_DEPTH - 0.001));
        assert!(mesh.positions.iter().any(|p| p[1] <= FLOOR + 0.001));
    }
    let b = glyph_geometry(Glyph::B);
    assert!(!b.contains(Vec3::new(-0.15, 0.8, 0.0), 0.0));
    assert!(!b.contains(Vec3::new(-0.15, -0.8, 0.0), 0.0));
    let r = glyph_geometry(Glyph::R);
    assert!(!r.contains(Vec3::new(-0.1, 0.8, 0.0), 0.0));
    assert!(r.contains(Vec3::new(-1.1, 0.8, 0.0), 0.1));
}

#[test]
fn packed_berries_are_contained_after_repeated_shaking() {
    for word in [false, true] {
        let mut sim = sim(word);
        {
            let world = sim.world();
            let presentation = world.resource::<Presentation>();
            assert_eq!(presentation.glyphs.len(), if word { 5 } else { 1 });
            if word {
                assert!(presentation.berries.len() > 150);
            } else {
                assert!((38..=41).contains(&presentation.berries.len()));
            }
        }
        for cycle in 0..4 {
            sim.tap("Space");
            sim.run(700.0);
            let world = sim.world();
            let p = world.resource::<Presentation>();
            let out: Vec<_> = p
                .berries
                .iter()
                .filter_map(|berry| {
                    let position = world.require::<Transform>(berry.entity).position;
                    let glyph = p
                        .glyphs
                        .iter()
                        .min_by(|a, b| {
                            (a.origin[0] - position.x)
                                .abs()
                                .total_cmp(&(b.origin[0] - position.x).abs())
                        })
                        .unwrap();
                    let local = position - Vec3::from_array(glyph.origin);
                    (!glyph_geometry(glyph.glyph).contains(local, 0.0))
                        .then_some((glyph.glyph, local))
                })
                .collect();
            assert!(
                out.is_empty(),
                "scene {word}, shake {cycle}, berries outside their cavity: {out:?}"
            );
        }
    }
}

#[test]
fn same_view_and_shakes_step_deterministically_and_reset() {
    let mut a = sim(false);
    let mut b = sim(false);
    for sim in [&mut a, &mut b] {
        sim.tap("ArrowLeft");
        sim.tap("Space");
        sim.run(420.0);
    }
    assert_eq!(a.world().hash(), b.world().hash());
    assert_eq!(a.save().unwrap(), b.save().unwrap());
    assert_ne!(
        a.local_position("camera"),
        sim(false).local_position("camera")
    );
    let reset = [
        Value::Bool(false),
        Value::Bool(false),
        Value::Bool(true),
        Value::Bool(true),
        Value::Number(0.0),
    ];
    a.bind(&reset, None).unwrap();
    let initial = sim(false);
    assert_eq!(
        a.local_position("berry-0-0"),
        initial.local_position("berry-0-0")
    );
}

#[test]
fn a_tap_on_one_r_leaves_the_other_r_at_rest() {
    let mut reference = sim(true);
    let mut sim = sim(true);
    let view = sim.world().resource::<Presentation>().clone();
    assert_eq!(view.glyphs[2].glyph, Glyph::R);
    assert_eq!(view.glyphs[3].glyph, Glyph::R);
    let p = Vec3::from_array(view.glyphs[3].origin) + Vec3::new(-1.06, -1.6, HALF_DEPTH);
    let target = projected(&sim, p);
    pointer(&mut sim, PointerPhase::Down, target, 0.0);
    pointer(&mut sim, PointerPhase::Up, target, 45.0);
    sim.run(140.0);
    reference.run(140.0);
    assert_eq!(
        sim.world().published("last_hit_slot"),
        Some(Value::Number(3.0))
    );
    assert!(greatest_movement(&berry_positions(&reference, 2), &berry_positions(&sim, 2)) < 0.0001);
    assert!(greatest_movement(&berry_positions(&reference, 3), &berry_positions(&sim, 3)) > 0.01);
}

#[test]
fn three_hundred_seeded_taps_keep_the_e_fill_inside() {
    let mut sim = sim(false);
    sim.run(500.0);
    let initial = berry_positions(&sim, 0);
    let glyph = glyph_geometry(Glyph::E);
    let mut seed = 0x455f_5441_u32;
    for tap in 0..300 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let sample = (seed >> 16) as f32 / u16::MAX as f32;
        let y = [-1.62, 0.0, 1.64][tap % 3] + (sample - 0.5) * 0.30;
        let x = 0.17 + 0.73 * sample;
        let target = projected(&sim, Vec3::new(x, y, HALF_DEPTH));
        let at = 500.0 + tap as f64 * 64.0;
        pointer(&mut sim, PointerPhase::Down, target, at);
        pointer(&mut sim, PointerPhase::Up, target, at + 18.0);
        sim.run(64.0);
        for berry in &sim.world().resource::<Presentation>().berries {
            let at = sim.world().require::<Transform>(berry.entity).position;
            assert!(
                glyph.contains(at, 0.0),
                "tap {tap}: berry escaped at {at:?}"
            );
        }
    }
    assert_eq!(sim.world().published("taps"), Some(Value::Number(300.0)));
    assert!(greatest_movement(&initial, &berry_positions(&sim, 0)) > 0.02);
}
