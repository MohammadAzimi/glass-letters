//! The glass studio. Exact owns the camera, frame attachments and composition.
mod berry;
mod gpu;

pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

use bytemuck::{Pod, Zeroable};
use exact_game_render::{
    exact_game::{Entity, Mat4, Quat, Vec3},
    exact_gpu::wgpu,
    hooks::Pipelines,
    FrameView, FrameWork, HookGpu, HookWork, Hooks, Needs, RenderError, RenderWorld, SceneCopy,
};
use glass_letters_logic::{
    glyph::{glyph_geometry, FLOOR, HEIGHT},
    Glyph, Presentation,
};
use gpu::{Geometry, InstanceBuffer, Resources, Target};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    detail: f32,
}

impl Vertex {
    fn new(position: Vec3, normal: Vec3, detail: f32) -> Self {
        Self {
            position: position.to_array(),
            normal: normal.to_array(),
            detail,
        }
    }
}

#[derive(Default)]
pub(crate) struct MeshData {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Instance {
    x: [f32; 4],
    y: [f32; 4],
    z: [f32; 4],
    position: [f32; 4],
}

impl Instance {
    fn new(matrix: Mat4, kind: f32, variation: f32) -> Self {
        let [mut x, mut y, z, position] = matrix.to_cols_array_2d();
        x[3] = kind;
        y[3] = variation;
        Self { x, y, z, position }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Globals {
    view_projection: [[f32; 4]; 4],
    inverse_view_projection: [[f32; 4]; 4],
    camera: [f32; 4],
    linear_depth: [f32; 4],
    screen_floor: [f32; 4],
    shadow_region: [f32; 4],
}

impl Globals {
    fn new(view: &FrameView<'_>, horizontal: [f32; 2]) -> Self {
        let projection = view.frame.proj * view.frame.view;
        let [left, right] = horizontal;
        Self {
            view_projection: projection.to_cols_array_2d(),
            inverse_view_projection: projection.inverse().to_cols_array_2d(),
            camera: view.frame.camera_position.extend(1.0).to_array(),
            linear_depth: (-view.frame.view.row(2)).to_array(),
            screen_floor: [view.pixels.0 as f32, view.pixels.1 as f32, FLOOR, HEIGHT],
            shadow_region: [left - 6.0, -2.0, (right - left + 9.0).recip(), 0.125],
        }
    }
}

#[derive(Default)]
struct Instances {
    values: Vec<Instance>,
    next: Vec<Instance>,
    gpu: InstanceBuffer,
}

impl Instances {
    fn upload(&mut self, gpu: &HookGpu<'_>, work: &mut HookWork, frame: &mut FrameWork) -> bool {
        if self.values == self.next {
            return false;
        }
        std::mem::swap(&mut self.values, &mut self.next);
        frame.upload_bytes += self.gpu.upload(gpu, &self.values, work);
        true
    }

    fn draw(&self, index: usize, mesh: &Geometry, pass: &mut wgpu::RenderPass<'_>) -> u64 {
        let end = (index + 1).min(self.values.len());
        self.draw_range(index..end, mesh, pass)
    }

    fn draw_all(&self, mesh: &Geometry, pass: &mut wgpu::RenderPass<'_>) -> u64 {
        self.draw_range(0..self.values.len(), mesh, pass)
    }

    fn draw_range(
        &self,
        range: std::ops::Range<usize>,
        mesh: &Geometry,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> u64 {
        if range.is_empty() {
            return 0;
        }
        let Some(buffer) = &self.gpu.buffer else {
            return 0;
        };
        pass.set_vertex_buffer(1, buffer.slice(..));
        mesh.draw(pass, range.start as u32..range.end as u32)
    }
}

#[derive(Default)]
struct Scene {
    glyph_meshes: Vec<(Glyph, Geometry)>,
    berry_meshes: Option<[Geometry; 2]>,
    glyphs: Vec<Glyph>,
    glass: Instances,
    fruit: [Instances; 2],
    entities: Vec<Entity>,
    shadow_dirty: bool,
    horizontal: [f32; 2],
}

impl Scene {
    fn extract(
        &mut self,
        gpu: &HookGpu<'_>,
        view: &FrameView<'_>,
        world: &RenderWorld<'_>,
        work: &mut HookWork,
        frame: &mut FrameWork,
    ) {
        self.entities.clear();
        self.glyphs.clear();
        self.glass.next.clear();
        for fruit in &mut self.fruit {
            fruit.next.clear();
        }
        self.horizontal = [-1.5, 1.5];
        if let Some(presentation) = world.resource::<Presentation>() {
            for glyph in &presentation.glyphs {
                self.ensure_glyph(gpu.device, glyph.glyph, work, frame);
                self.glyphs.push(glyph.glyph);
                let origin = Vec3::from_array(glyph.origin);
                let half_width = 0.5 * glyph.glyph.width();
                self.horizontal[0] = self.horizontal[0].min(origin.x - half_width);
                self.horizontal[1] = self.horizontal[1].max(origin.x + half_width);
                self.glass.next.push(Instance::new(
                    Mat4::from_translation(origin),
                    0.0,
                    half_width,
                ));
            }
            for fruit in &presentation.berries {
                if !world.is_visible(fruit.entity) {
                    continue;
                }
                self.entities.push(fruit.entity);
                let Some(pose) = view
                    .pose(fruit.entity)
                    .or_else(|| world.global(fruit.entity))
                else {
                    continue;
                };
                let variation = fruit.variation.clamp(0.0, 1.0);
                let orientation = Quat::from_rotation_y(variation * 5.38)
                    * Quat::from_rotation_x(variation * 2.45 + 0.45)
                    * Quat::from_rotation_z(variation * 3.71);
                let transform = pose
                    * Mat4::from_scale_rotation_translation(
                        Vec3::splat(fruit.radius),
                        orientation,
                        Vec3::ZERO,
                    );
                let kind = usize::from(fruit.raspberry);
                self.fruit[kind]
                    .next
                    .push(Instance::new(transform, kind as f32 + 1.0, variation));
            }
        }
        if self.berry_meshes.is_none() {
            self.berry_meshes = Some([
                upload_mesh(
                    gpu.device,
                    "blackberry mesh",
                    &berry::blackberry(),
                    work,
                    frame,
                ),
                upload_mesh(
                    gpu.device,
                    "raspberry mesh",
                    &berry::raspberry(),
                    work,
                    frame,
                ),
            ]);
        }
        self.shadow_dirty |= self.glass.upload(gpu, work, frame);
        for fruit in &mut self.fruit {
            self.shadow_dirty |= fruit.upload(gpu, work, frame);
        }
    }

    fn ensure_glyph(
        &mut self,
        device: &wgpu::Device,
        glyph: Glyph,
        work: &mut HookWork,
        frame: &mut FrameWork,
    ) {
        if self.glyph_meshes.iter().any(|(key, _)| *key == glyph) {
            return;
        }
        let mesh = &glyph_geometry(glyph).glass;
        let vertices = mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .map(|(&position, &normal)| Vertex {
                position,
                normal,
                detail: 0.0,
            })
            .collect();
        let data = MeshData {
            vertices,
            indices: mesh.indices.clone(),
        };
        self.glyph_meshes.push((
            glyph,
            upload_mesh(device, "bevelled glass letter mesh", &data, work, frame),
        ));
    }

    fn draw_glass(&self, pass: &mut wgpu::RenderPass<'_>, work: &mut FrameWork) {
        for (index, glyph) in self.glyphs.iter().enumerate() {
            if let Some((_, mesh)) = self.glyph_meshes.iter().find(|(key, _)| key == glyph) {
                count(self.glass.draw(index, mesh, pass), work);
            }
        }
    }

    fn draw_fruit(&self, pass: &mut wgpu::RenderPass<'_>, work: &mut FrameWork) {
        if let Some(meshes) = &self.berry_meshes {
            for (instances, mesh) in self.fruit.iter().zip(meshes) {
                count(instances.draw_all(mesh, pass), work);
            }
        }
    }
}

fn count(triangles: u64, work: &mut FrameWork) {
    if triangles > 0 {
        work.draws += 1;
        work.triangles += triangles;
    }
}

fn upload_mesh(
    device: &wgpu::Device,
    label: &str,
    data: &MeshData,
    work: &mut HookWork,
    frame: &mut FrameWork,
) -> Geometry {
    work.buffers += 2;
    frame.upload_bytes += gpu::upload_size(&data.vertices) + gpu::upload_size(&data.indices);
    Geometry::new(device, label, data)
}

/// The game's Exact render hooks.
#[derive(Default)]
pub struct Passes {
    resources: Option<Resources>,
    pipelines: Pipelines<gpu::Pipelines>,
    pipeline_key: Option<(u32, Target)>,
    pipeline_epoch: u32,
    scene: Scene,
    work: HookWork,
    frame: FrameWork,
    report: String,
}

impl Passes {
    fn current(&self) -> Option<&gpu::Pipelines> {
        let (_, target) = self.pipeline_key?;
        self.pipelines
            .get()
            .filter(|pipelines| pipelines.target == target)
    }
}

impl Hooks for Passes {
    fn prepare(
        &mut self,
        gpu: &HookGpu<'_>,
        view: &FrameView<'_>,
        world: &RenderWorld<'_>,
    ) -> Result<(), RenderError> {
        let target = Target::new(view);
        let key = (view.time.shader_generation, target);
        if self.pipeline_key != Some(key) {
            self.pipeline_key = Some(key);
            self.pipeline_epoch = self.pipeline_epoch.wrapping_add(1);
            self.work.pipelines += 4;
            self.scene.shadow_dirty = true;
        }
        let resources = self.resources.get_or_insert_with(|| {
            self.work.buffers += 1;
            self.work.textures += 1;
            self.scene.shadow_dirty = true;
            Resources::new(gpu.device)
        });
        self.pipelines.update(gpu.device, self.pipeline_epoch, || {
            gpu::Pipelines::new(gpu, target, resources)
        });
        self.scene
            .extract(gpu, view, world, &mut self.work, &mut self.frame);
        let globals = Globals::new(view, self.scene.horizontal);
        self.frame.upload_bytes += resources.uniforms(gpu.queue, &globals);
        let [blackberries, raspberries] =
            self.scene.fruit.each_ref().map(|fruit| fruit.values.len());
        self.report.clear();
        use std::fmt::Write;
        let _ = write!(
            self.report,
            "{{\"glyphs\":{},\"blackberries\":{blackberries},\"raspberries\":{raspberries}}}",
            self.scene.glyphs.len()
        );
        Ok(())
    }

    fn drawable(&self) -> bool {
        self.current().is_some()
    }

    fn needs(&self) -> Needs {
        if self.pipelines.pending() {
            Needs::SCENE_COPY | Needs::PENDING
        } else {
            Needs::SCENE_COPY
        }
    }

    fn entities(&self) -> &[Entity] {
        &self.scene.entities
    }

    fn report(&self) -> Option<&str> {
        (!self.report.is_empty()).then_some(&self.report)
    }

    fn error(&self) -> Option<&str> {
        self.pipelines.error()
    }

    fn work(&self) -> Option<HookWork> {
        Some(self.work)
    }

    fn frame_work(&self) -> Option<FrameWork> {
        Some(self.frame)
    }

    fn item_name(&self) -> &'static str {
        "objects"
    }

    fn compute(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        _: &FrameView<'_>,
    ) -> Result<(), RenderError> {
        if !self.scene.shadow_dirty {
            return Ok(());
        }
        let Some(pipelines) = self.current() else {
            return Ok(());
        };
        let resources = self.resources.as_ref().unwrap();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("project letter and fruit shadows"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &resources.shadow,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipelines.shadow);
        pass.set_bind_group(0, &resources.globals, &[]);
        let mut offscreen = FrameWork::default();
        self.scene.draw_glass(&mut pass, &mut offscreen);
        self.scene.draw_fruit(&mut pass, &mut offscreen);
        self.scene.shadow_dirty = false;
        Ok(())
    }

    fn opaque(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        _: &FrameView<'_>,
    ) -> Result<(), RenderError> {
        let Some(pipelines) = self.current() else {
            return Ok(());
        };
        let resources = self.resources.as_ref().unwrap();
        pass.set_pipeline(&pipelines.floor);
        pass.set_bind_group(0, &resources.globals, &[]);
        pass.set_bind_group(1, &resources.floor_inputs, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&pipelines.fruit);
        pass.set_bind_group(0, &resources.globals, &[]);
        count(1, &mut self.frame);
        self.scene.draw_fruit(pass, &mut self.frame);
        self.frame.items += self
            .scene
            .fruit
            .iter()
            .map(|fruit| fruit.values.len() as u64)
            .sum::<u64>();
        Ok(())
    }

    fn surface(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        scene_copy: &SceneCopy<'_>,
        _: &FrameView<'_>,
    ) -> Result<(), RenderError> {
        let Some(pipeline) = self.current().map(|p| p.glass.clone()) else {
            return Ok(());
        };
        let resources = self.resources.as_mut().unwrap();
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &resources.globals, &[]);
        pass.set_bind_group(1, resources.scene_inputs(scene_copy), &[]);
        self.scene.draw_glass(pass, &mut self.frame);
        self.frame.items += self.scene.glyphs.len() as u64;
        Ok(())
    }
}
