use std::collections::{BTreeMap, BTreeSet};

use exact_game::{
    math, Actions, Args, Bloom, Camera, Color, Component, Data, Entity, Environment, Game, Input,
    PointerPhase, Quat, Resource, Transform, Value, Vec2, Vec3, World,
};
use exact_game_physics::{self as physics, Body, BounceCombine, Collider, Physics, Shape};

use crate::collision_audio;
use crate::glyph::{glyph_geometry, Glyph, WordSpec, HEIGHT};

const CAMERA: &str = "camera";
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);
const INIT_ASPECT: f32 = 0.72;
const DRAG_SLOP: f32 = 7.0;
const FOV: f32 = 33.0;
const MAX_TAP_DISTANCE: f32 = 1.15;

#[derive(Default, Args)]
pub struct GlassArgs {
    #[restart]
    pub berry: bool,
    #[live]
    pub reduced_motion: bool,
    #[live]
    pub muted: bool,
    #[restart]
    pub reset: bool,
    #[live]
    pub shake: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct RenderGlyph {
    pub glyph: Glyph,
    pub origin: [f32; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Data)]
pub struct RenderBerry {
    pub slot: u32,
    pub entity: Entity,
    pub radius: f32,
    pub raspberry: bool,
    pub variation: f32,
}

#[derive(Clone, Debug, Default, Resource)]
pub struct Presentation {
    pub berry: bool,
    pub glyphs: Vec<RenderGlyph>,
    pub berries: Vec<RenderBerry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactKind {
    Glass,
    Berry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    pub kind: ImpactKind,
    pub point: [f32; 3],
    pub speed: f32,
}

#[derive(Default, Clone, Copy, Data)]
struct Gesture {
    id: u64,
    start: Vec2,
    previous: Vec2,
    drag: bool,
}

#[derive(Default, Resource)]
struct Controls {
    orbit: Vec2,
    last_shake: u32,
    aspect: f32,
    gesture: Option<Gesture>,
}

#[derive(Default, Clone, Component)]
struct Berry {
    slot: u32,
    radius: f32,
}

#[derive(Default, Clone, Component)]
struct Shell {
    slot: u32,
    glyph: Glyph,
}

#[derive(Default, Clone, Resource)]
struct Inspection {
    taps: u32,
    last_hit_slot: i32,
    shakes: u32,
    glass_impacts: u32,
    berry_impacts: u32,
}

#[derive(Default, Data)]
struct Readout {
    berry_count: u32,
    glyph_count: u32,
    taps: u32,
    last_hit_slot: i32,
    shakes: u32,
    glass_impacts: u32,
    berry_impacts: u32,
}

pub struct GlassLetters;
impl Game for GlassLetters {
    const ID: &'static str = "glass-letters";
    const HZ: u32 = 60;
    const ASSETS: &'static [&'static str] = collision_audio::ASSETS;
    type Args = GlassArgs;

    fn register(w: &mut World, _: &BTreeMap<&str, Value>) {
        physics::register(w);
        w.register::<Berry>()
            .register::<Shell>()
            .register_resource::<Controls>()
            .register_resource::<Presentation>()
            .register_resource::<Inspection>();
    }

    fn actions() -> Actions {
        Actions::new()
            .button("shake", &["Space", "Enter"])
            .button("home", &["Home"])
            .button("left", &["ArrowLeft"])
            .button("right", &["ArrowRight"])
            .button("up", &["ArrowUp"])
            .button("down", &["ArrowDown"])
    }

    fn setup(w: &mut World, args: &GlassArgs) {
        w.insert_resource(Environment {
            background: Some(Color([0.005, 0.007, 0.010])),
            fog: None,
            bloom: Some(Bloom {
                threshold: 1.6,
                intensity: 0.06,
                radius: 1.2,
            }),
            ..Environment::default()
        });
        w.insert_resource(Controls {
            orbit: initial_orbit(args.berry),
            last_shake: args.shake,
            aspect: INIT_ASPECT,
            gesture: None,
        });
        w.insert_resource(Inspection {
            last_hit_slot: -1,
            ..Inspection::default()
        });
        w.spawn_named(
            CAMERA,
            (
                Transform::default(),
                Camera {
                    fov_y_degrees: FOV,
                    near: 0.05,
                    far: 100.0,
                    ..Camera::default()
                },
            ),
        );
        let scene = make_scene(w, args.berry);
        w.insert_resource(scene);
        w.resource_mut::<Physics>().solver_iterations = 6;
        for _ in 0..75 {
            physics::step(w);
            if physics::quiescent(w) {
                break;
            }
        }
        collision_audio::setup(w);
        refresh_camera(w);
        publish(w);
    }

    fn first_frame(w: &mut World, input: &Input, _: &GlassArgs) {
        update_viewport(w, input.viewport());
        refresh_camera(w);
    }

    fn tick(w: &mut World, input: &Input, args: &GlassArgs) {
        let aspect_changed = update_viewport(w, input.viewport());
        let (orbit_changed, hit_position) = controls(w, input, args.berry);
        if orbit_changed || aspect_changed {
            refresh_camera(w);
        }
        if let Some(position) = hit_position {
            if let Some((origin, direction)) = view_ray(w, position, input.viewport()) {
                tap(w, origin, direction, args.reduced_motion);
            }
        }
        let shake_requested = {
            let mut controls = w.resource_mut::<Controls>();
            let changed = controls.last_shake != args.shake;
            if changed {
                controls.last_shake = args.shake;
            }
            changed || input.pressed("shake")
        };
        if shake_requested {
            shake(w, args.reduced_motion);
        }
        let impacts = simulate(w);
        let camera = *w.require::<Transform>(CAMERA);
        let aspect = w.resource::<Controls>().aspect;
        let right = camera.rotation * Vec3::X;
        let front = camera.rotation * -Vec3::Z;
        collision_audio::tick(w, impacts, args.muted, move |p| {
            let delta = Vec3::from_array(p) - camera.position;
            let depth = delta.dot(front).max(0.10);
            delta.dot(right) / (depth * horizontal_tangent(aspect))
        });
        publish(w);
    }

    fn render_idle(w: &World, _: &GlassArgs) -> bool {
        physics::quiescent(w)
    }
}

fn initial_orbit(word: bool) -> Vec2 {
    if word {
        Vec2::new(0.09, 0.12)
    } else {
        Vec2::new(0.046, 0.055)
    }
}

fn horizontal_tangent(aspect: f32) -> f32 {
    let half = FOV.to_radians() * 0.5;
    aspect * math::sin(half) / math::cos(half)
}

fn update_viewport(w: &World, viewport: Vec2) -> bool {
    if viewport.min_element() <= 0.0 || !viewport.is_finite() {
        return false;
    }
    let next = viewport.x / viewport.y;
    if (w.resource::<Controls>().aspect - next).abs() <= 0.0001 {
        return false;
    }
    w.resource_mut::<Controls>().aspect = next;
    true
}

fn refresh_camera(w: &World) {
    let (orbit, aspect) = {
        let c = w.resource::<Controls>();
        (c.orbit, c.aspect)
    };
    let view = w.resource::<Presentation>();
    let span = view
        .glyphs
        .last()
        .map(|g| g.origin[0] + g.glyph.width() * 0.5)
        .unwrap_or(Glyph::E.width() * 0.5);
    let tangent_y = horizontal_tangent(1.0);
    let dist_y = (HEIGHT * 0.5 + 0.31) / tangent_y;
    // Allow room for the floor reflection and for the nearest face to sweep
    // toward the viewer when the camera orbits an edge.
    let half_width = if view.berry { span + 0.4 } else { 1.85 };
    let distance = dist_y.max(half_width / horizontal_tangent(aspect)) + 0.77;
    let orbit_rotation = Quat::from_rotation_y(orbit.x) * Quat::from_rotation_x(-orbit.y);
    let target = Vec3::new(0.0, if view.berry { -0.07 } else { -0.17 }, 0.0);
    let eye = target + orbit_rotation * Vec3::new(0.0, 0.0, distance);
    *w.require_mut::<Transform>(CAMERA) =
        Transform::at(eye.x, eye.y, eye.z).looking_at(target, Vec3::Y);
}

fn view_ray(w: &World, point: Vec2, size: Vec2) -> Option<(Vec3, Vec3)> {
    if size.min_element() <= 0.0 || !point.is_finite() {
        return None;
    }
    let camera = w.require::<Camera>(CAMERA);
    let transform = w.require::<Transform>(CAMERA);
    let clip = Vec3::new(
        2.0 * point.x / size.x - 1.0,
        1.0 - 2.0 * point.y / size.y,
        0.0,
    );
    let near = camera.matrix(size).inverse().project_point3(clip);
    let direction = transform.rotation * near.normalize();
    Some((transform.position, direction))
}

fn controls(w: &World, input: &Input, word: bool) -> (bool, Option<Vec2>) {
    let mut state = w.resource_mut::<Controls>();
    let before = state.orbit;
    let mut motion = Vec2::ZERO;
    let mut tap_point = None;
    for edge in input.pointer_events() {
        match edge.phase {
            PointerPhase::Down if state.gesture.is_none() => {
                state.gesture = Some(Gesture {
                    id: edge.id,
                    previous: edge.position,
                    start: edge.position,
                    drag: false,
                });
            }
            PointerPhase::Up | PointerPhase::Cancel => {
                if let Some(gesture) = state.gesture.filter(|g| g.id == edge.id) {
                    if edge.phase == PointerPhase::Up {
                        if gesture.drag || gesture.start.distance(edge.position) > DRAG_SLOP {
                            motion += edge.position - gesture.previous;
                        } else {
                            tap_point = Some(edge.position);
                        }
                    }
                    state.gesture = None;
                }
            }
            _ => {}
        }
    }
    if let Some(gesture) = state.gesture.as_mut() {
        if let Some(p) = input
            .pointers()
            .iter()
            .find(|p| p.id == gesture.id && p.down)
        {
            gesture.drag |= p.position.distance(gesture.start) > DRAG_SLOP;
            if gesture.drag && p.position.is_finite() {
                motion += p.position - gesture.previous;
                gesture.previous = p.position;
            }
        }
    }
    motion.x += 34.0 * (input.pressed("right") as i32 - input.pressed("left") as i32) as f32;
    motion.y += 34.0 * (input.pressed("down") as i32 - input.pressed("up") as i32) as f32;
    let scale = (5.0 / input.viewport().min_element().max(400.0)).min(0.012);
    state.orbit += Vec2::new(-motion.x, motion.y) * scale;
    if word {
        state.orbit.x = state.orbit.x.clamp(-0.33, 0.33);
        state.orbit.y = state.orbit.y.clamp(-0.08, 0.34);
    } else {
        state.orbit.x = (state.orbit.x + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        state.orbit.y = state.orbit.y.clamp(-0.30, 0.96);
    }
    if input.pressed("home") {
        state.orbit = initial_orbit(word);
    }
    (
        (before - state.orbit).length_squared() > 0.0000000001,
        tap_point,
    )
}

fn make_scene(w: &mut World, word: bool) -> Presentation {
    let word_spec = if word {
        WordSpec::BERRY
    } else {
        WordSpec::LETTER_E
    };
    let mut scene = Presentation {
        berry: word,
        ..Presentation::default()
    };
    w.reseed(0xc0a1_03d4_8a75);
    for (slot, (glyph, x)) in word_spec.layout().enumerate() {
        let origin = Vec3::new(x, 0.0, 0.0);
        let layer = shell_layer(slot as u32);
        let (vertices, indices) = glyph_geometry(glyph).cavity.collider();
        w.spawn_named(
            format!("glyph-{slot}"),
            (
                Transform::at(x, 0.0, 0.0),
                Shell {
                    slot: slot as u32,
                    glyph,
                },
                Collider {
                    shape: Shape::Mesh { vertices, indices },
                    friction: 0.48,
                    bounce: 0.36,
                    bounce_combine: BounceCombine::Max,
                    layer,
                    mask: berry_layer(slot as u32),
                    ..Collider::default()
                },
            ),
        );
        scene.glyphs.push(RenderGlyph {
            glyph,
            origin: origin.to_array(),
        });
        pack(w, &mut scene.berries, glyph, origin, slot as u32, word);
    }
    scene
}

fn berry_layer(slot: u32) -> u32 {
    1 << (slot * 2)
}
fn shell_layer(slot: u32) -> u32 {
    1 << (slot * 2 + 1)
}

#[derive(Clone, Copy)]
enum Fruit {
    Blackberry,
    Raspberry,
    FrontFacingRaspberry,
}

fn fill_points(word: bool) -> Vec<(Vec3, Option<Fruit>)> {
    if !word {
        use Fruit::{Blackberry as B, FrontFacingRaspberry as O, Raspberry as R};
        // Stagger the two layers so the fruit can lean against one another
        // along the stem and sit at different heights on the shelves.
        return [
            // Stem and the upper bend.
            (-0.97, -1.65, 0.17, B),
            (-0.71, -1.61, -0.18, R),
            (-0.68, -1.24, 0.18, R),
            (-1.02, -1.20, -0.16, B),
            (-0.91, -0.96, 0.17, B),
            (-0.64, -0.77, -0.18, B),
            (-1.00, -0.56, -0.16, B),
            (-0.67, -0.50, 0.18, B),
            (-1.02, -0.21, 0.16, B),
            (-0.68, -0.06, -0.18, B),
            (-0.66, 0.12, 0.19, R),
            (-1.04, 0.24, -0.17, R),
            (-0.81, 0.50, 0.18, B),
            (-0.65, 0.67, -0.18, B),
            (-1.03, 0.81, 0.15, B),
            (-0.83, 1.09, -0.18, B),
            (-0.62, 1.22, 0.16, O),
            (-1.02, 1.43, -0.15, B),
            (-0.99, 1.66, 0.16, O),
            (-0.63, 1.70, -0.15, B),
            // Top shelf.
            (-0.25, 1.57, 0.14, B),
            (0.03, 1.58, -0.18, B),
            (0.28, 1.52, 0.15, B),
            (0.61, 1.63, -0.16, R),
            (0.98, 1.62, 0.17, O),
            // Middle shelf.
            (-0.38, -0.03, 0.17, R),
            (-0.06, 0.00, -0.17, B),
            (0.15, -0.01, 0.17, B),
            (0.52, -0.02, -0.17, R),
            (0.63, -0.02, 0.17, O),
            // Bottom shelf.
            (-0.45, -1.62, 0.16, B),
            (-0.13, -1.65, -0.18, R),
            (0.12, -1.58, 0.17, R),
            (0.37, -1.59, -0.17, B),
            (0.61, -1.64, 0.16, B),
            (0.93, -1.60, -0.17, B),
            (1.03, -1.61, 0.17, R),
            // Supporting pockets at the upper bend and along the top shelf.
            (-1.06, 1.67, -0.15, B),
            (-0.76, 1.55, 0.15, O),
            (0.01, 1.64, 0.16, B),
            (0.98, 1.66, -0.17, R),
        ]
        .into_iter()
        .map(|(x, y, z, fruit)| (Vec3::new(x, y, 0.75 * z), Some(fruit)))
        .collect();
    }
    let lattice = 0.302;
    let mut points = Vec::new();
    for row in 0..17 {
        for slice in 0..4 {
            for column in -7..=7 {
                let x = lattice * (column as f32 + 0.5 * ((row + slice) % 2) as f32);
                let y = -1.90 + lattice * 0.87 * row as f32;
                let z = lattice * 0.866 * (slice as f32 - 1.5);
                points.push((Vec3::new(x, y, z), None));
            }
        }
    }
    points
}

fn pack(
    w: &mut World,
    berries: &mut Vec<RenderBerry>,
    glyph: Glyph,
    origin: Vec3,
    slot: u32,
    word: bool,
) {
    let geometry = glyph_geometry(glyph);
    let mut local_index = 0;
    for (point, fruit) in fill_points(word) {
        let pick = w.rand(0.0..1.0);
        let raspberry = match fruit {
            Some(Fruit::Blackberry) => false,
            Some(Fruit::Raspberry | Fruit::FrontFacingRaspberry) => true,
            None => pick < 0.43,
        };
        let variation = w.rand(0.0..1.0);
        let radius = match (word, raspberry) {
            (true, true) => 0.136 + 0.033 * variation,
            (true, false) => 0.113 + 0.026 * variation,
            (false, true) => 0.233 + 0.050 * variation,
            (false, false) => 0.218 + 0.067 * variation,
        };
        let jitter = if word { 0.034 } else { 0.012 };
        let local = point
            + Vec3::new(
                w.rand(-jitter..jitter),
                w.rand(-jitter..jitter),
                w.rand(-jitter..jitter),
            );
        if !geometry.contains(local, radius + 0.007) {
            continue;
        }
        if word {
            let Some((floor, _)) = geometry.cavity.ray(local, -Vec3::Y) else {
                continue;
            };
            if floor > 0.98 + w.rand(-0.15..0.20) || pick > 0.985 {
                continue;
            }
        }
        let p = origin + local;
        let mut pose = Transform::at(p.x, p.y, p.z);
        pose.rotation = if matches!(fruit, Some(Fruit::FrontFacingRaspberry)) {
            Quat::from_rotation_x(w.rand(1.05..1.67)) * Quat::from_rotation_z(w.rand(-0.50..0.50))
        } else {
            Quat::from_rotation_y(w.rand(0.0..std::f32::consts::TAU))
                * Quat::from_rotation_x(w.rand(-1.5..1.5))
        };
        let layer = berry_layer(slot);
        let entity = w.spawn_named(
            format!("berry-{slot}-{local_index}"),
            (
                pose,
                Berry { slot, radius },
                Body {
                    mass: if raspberry { 0.016 } else { 0.010 },
                    damping: 0.52,
                    spin_damping: 2.2,
                    ccd: true,
                    ..Body::default()
                },
                Collider {
                    shape: Shape::Sphere { radius },
                    friction: 0.56,
                    bounce: 0.24,
                    layer,
                    mask: layer | shell_layer(slot),
                    ..Collider::default()
                },
            ),
        );
        berries.push(RenderBerry {
            slot,
            entity,
            radius,
            raspberry,
            variation,
        });
        local_index += 1;
    }
}

fn tap(w: &World, origin: Vec3, direction: Vec3, reduced: bool) {
    let scene = w.resource::<Presentation>();
    let hit = scene
        .glyphs
        .iter()
        .enumerate()
        .filter_map(|(slot, g)| {
            glyph_geometry(g.glyph)
                .hit_glass(origin - Vec3::from_array(g.origin), direction)
                .map(|(distance, normal)| (distance, normal, slot as u32))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((distance, normal, slot)) = hit else {
        return;
    };
    let point = origin + direction * distance;
    let mut touched: Vec<_> = w
        .query::<(&Berry, &Transform)>()
        .iter()
        .filter_map(|(e, (berry, pose))| {
            let offset = pose.position - point;
            let distance = offset.length();
            (berry.slot == slot && distance < MAX_TAP_DISTANCE).then_some((e, distance, offset))
        })
        .collect();
    touched.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    for (entity, distance, offset) in touched.into_iter().take(15) {
        let proximity = 1.0 - distance / MAX_TAP_DISTANCE;
        let weight = proximity * proximity;
        let outward = offset.normalize_or_zero();
        let delta = (outward * 0.8 - normal * 0.36 + Vec3::Y * 0.88)
            * weight
            * if reduced { 3.2 } else { 6.5 };
        kick(w, entity, delta);
    }
    let mut stats = w.resource_mut::<Inspection>();
    stats.taps += 1;
    stats.last_hit_slot = slot as i32;
}

fn kick(w: &World, entity: Entity, delta: Vec3) {
    if delta.length_squared() <= 0.0025 {
        return;
    }
    let mut body = w.require_mut::<Body>(entity);
    body.asleep = false;
    body.velocity = (body.velocity + delta).clamp_length_max(6.5);
    body.spin = (body.spin + Vec3::Y.cross(delta) * 5.2).clamp_length_max(18.0);
}

fn shake(w: &mut World, reduced: bool) {
    let entities: Vec<_> = w.query::<&Berry>().iter().map(|(e, _)| e).collect();
    for entity in entities {
        let speed = if reduced { 0.65 } else { 1.0 };
        let direction = Vec3::new(w.rand(-1.1..1.1), w.rand(0.8..2.8), w.rand(-1.0..1.0));
        kick(w, entity, speed * direction);
    }
    w.resource_mut::<Inspection>().shakes += 1;
}

#[derive(Clone, Copy)]
struct Motion {
    position: Vec3,
    velocity: Vec3,
    radius: f32,
}

fn simulate(w: &mut World) -> Vec<Impact> {
    if physics::quiescent(w) {
        return Vec::new();
    }
    let dt = w.dt();
    let before: BTreeMap<_, _> = w
        .query::<(&Berry, &Transform, &Body)>()
        .iter()
        .map(|(id, (berry, pose, body))| {
            (
                id,
                Motion {
                    position: pose.position,
                    velocity: body.velocity,
                    radius: berry.radius,
                },
            )
        })
        .collect();
    physics::step(w);
    let events = physics::events(w);
    let mut glass = BTreeSet::new();
    let mut impacts = Vec::new();
    for touch in events.iter().filter(|t| t.began) {
        match (before.get(&touch.a), before.get(&touch.b)) {
            (Some(a), Some(b)) => {
                let normal = (b.position - a.position).normalize_or_zero();
                let speed = (a.velocity - b.velocity).dot(normal);
                if speed > 0.36 {
                    impacts.push(Impact {
                        kind: ImpactKind::Berry,
                        point: (a.position + normal * a.radius).to_array(),
                        speed,
                    });
                }
            }
            (Some(berry), None) => {
                if glass.insert(touch.a) {
                    if let Some(hit) = shell_impact(w, berry, touch.b, dt) {
                        impacts.push(hit);
                    }
                }
            }
            (None, Some(berry)) => {
                if glass.insert(touch.b) {
                    if let Some(hit) = shell_impact(w, berry, touch.a, dt) {
                        impacts.push(hit);
                    }
                }
            }
            (None, None) => {}
        }
    }
    drop(events);
    let mut stats = w.resource_mut::<Inspection>();
    for impact in &impacts {
        match impact.kind {
            ImpactKind::Glass => stats.glass_impacts += 1,
            ImpactKind::Berry => stats.berry_impacts += 1,
        }
    }
    impacts
}

fn shell_impact(w: &World, berry: &Motion, shell: Entity, dt: f32) -> Option<Impact> {
    let shell_info = w.get::<Shell>(shell)?;
    let shell_origin = w.require::<Transform>(shell).position;
    let surface = &glyph_geometry(shell_info.glyph).cavity;
    let velocity = berry.velocity + GRAVITY * dt;
    let direction = velocity.normalize_or_zero();
    let center = berry.position - shell_origin;
    if velocity.length_squared() < 0.22 {
        return None;
    }
    let mut best: Option<(f32, Vec3)> = None;
    // Sample along motion and the six box axes. The former catches slanted
    // walls and the latter catches glancing approaches that miss the same face
    // along the motion ray.
    for ray in [
        direction,
        Vec3::X,
        -Vec3::X,
        Vec3::Y,
        -Vec3::Y,
        Vec3::Z,
        -Vec3::Z,
    ] {
        let Some((distance, normal)) = surface.ray(center, ray) else {
            continue;
        };
        let speed = -velocity.dot(normal);
        if distance <= berry.radius + speed.max(0.0) * dt + 0.026
            && speed > 0.46
            && best.is_none_or(|(s, _)| speed > s)
        {
            best = Some((speed, berry.position + distance * ray));
        }
    }
    best.map(|(speed, point)| Impact {
        kind: ImpactKind::Glass,
        point: point.to_array(),
        speed,
    })
}

fn publish(w: &mut World) {
    let read = {
        let stats = w.resource::<Inspection>();
        let view = w.resource::<Presentation>();
        Readout {
            berry_count: view.berries.len() as u32,
            glyph_count: view.glyphs.len() as u32,
            taps: stats.taps,
            last_hit_slot: stats.last_hit_slot,
            shakes: stats.shakes,
            glass_impacts: stats.glass_impacts,
            berry_impacts: stats.berry_impacts,
        }
    };
    w.publish_record(&read);
}
