use std::{mem::size_of, ops::Range};

use bytemuck::{bytes_of, cast_slice, Pod};
use exact_game_render::{exact_gpu::wgpu, FrameView, HookGpu, HookWork, SceneCopy};
use wgpu::util::DeviceExt;

use crate::{shaders::studio, Globals, Instance, MeshData, Vertex};

const SHADOW_SIZE: u32 = 768;
// Match the 3:1 shadow-to-reflection split in studio.wgsl.
const REFLECTION_ROWS: u32 = 256;
const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32, 7 => Float32x2];
const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 8 => Float32x4, 9 => Float32x4];

pub(crate) struct Geometry {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

impl Geometry {
    pub(crate) fn new(device: &wgpu::Device, label: &str, data: &MeshData) -> Self {
        let create = |contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vertices: create(cast_slice(&data.vertices), wgpu::BufferUsages::VERTEX),
            indices: create(cast_slice(&data.indices), wgpu::BufferUsages::INDEX),
            count: data.indices.len() as u32,
        }
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, range: Range<u32>) -> u64 {
        if self.count == 0 || range.is_empty() {
            return 0;
        }
        let triangles = u64::from(self.count / 3) * u64::from(range.len() as u32);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, range);
        triangles
    }
}

#[derive(Default)]
pub(crate) struct InstanceBuffer {
    pub(crate) buffer: Option<wgpu::Buffer>,
    capacity: usize,
}

impl InstanceBuffer {
    pub(crate) fn upload(
        &mut self,
        gpu: &HookGpu<'_>,
        values: &[Instance],
        work: &mut HookWork,
    ) -> u64 {
        if values.is_empty() {
            return 0;
        }
        if values.len() > self.capacity {
            self.capacity = values.len().next_power_of_two();
            self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass letters instances"),
                size: (self.capacity * size_of::<Instance>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            work.buffers += 1;
        }
        let bytes = cast_slice(values);
        gpu.queue
            .write_buffer(self.buffer.as_ref().unwrap(), 0, bytes);
        bytes.len() as u64
    }
}

pub(crate) struct Resources {
    device: wgpu::Device,
    pub(crate) globals: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    global_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    pub(crate) blur_inputs: wgpu::BindGroup,
    pub(crate) penumbra: wgpu::TextureView,
    scene_layout: wgpu::BindGroupLayout,
    pub(crate) shadow: wgpu::TextureView,
    pub(crate) floor_inputs: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    scene_inputs: Option<(wgpu::TextureView, wgpu::TextureView, wgpu::BindGroup)>,
}

impl Resources {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let global_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass letters uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size_of::<Globals>() as u64),
                },
                count: None,
            }],
        });
        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass letters projected shadow"),
            entries: &[texture(0, true), sampler(1)],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("combined studio shadows"),
            entries: &[texture(0, true), sampler(1), texture(5, true)],
        });
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass letters scene copy"),
            entries: &[texture(2, true), texture(3, false), sampler(4)],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass letters uniforms"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass letters uniforms"),
            layout: &global_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let shadow = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("glass letters shadow and reflection atlas"),
                size: wgpu::Extent3d {
                    width: SHADOW_SIZE,
                    height: SHADOW_SIZE + REFLECTION_ROWS,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SHADOW_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass letters linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let penumbra = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("soft projected shadow"),
                size: wgpu::Extent3d {
                    width: 256,
                    height: 256,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SHADOW_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let blur_inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("unfiltered atlas"),
            layout: &blur_layout,
            entries: &[
                bind_texture(0, &shadow),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let floor_inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass letters projected shadow"),
            layout: &shadow_layout,
            entries: &[
                bind_texture(0, &shadow),
                bind_texture(5, &penumbra),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            device: device.clone(),
            globals,
            uniform,
            global_layout,
            shadow_layout,
            blur_layout,
            blur_inputs,
            penumbra,
            scene_layout,
            shadow,
            floor_inputs,
            sampler,
            scene_inputs: None,
        }
    }

    pub(crate) fn uniforms(&self, queue: &wgpu::Queue, globals: &Globals) -> u64 {
        let bytes = bytes_of(globals);
        queue.write_buffer(&self.uniform, 0, bytes);
        bytes.len() as u64
    }

    pub(crate) fn scene_inputs(&mut self, scene: &SceneCopy<'_>) -> &wgpu::BindGroup {
        let same = self
            .scene_inputs
            .as_ref()
            .is_some_and(|(color, depth, _)| color == scene.color && depth == scene.depth);
        if !same {
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass letters scene copy"),
                layout: &self.scene_layout,
                entries: &[
                    bind_texture(2, scene.color),
                    bind_texture(3, scene.depth),
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.scene_inputs = Some((scene.color.clone(), scene.depth.clone(), group));
        }
        &self.scene_inputs.as_ref().unwrap().2
    }
}

fn texture(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn bind_texture(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) color: wgpu::TextureFormat,
    pub(crate) depth: wgpu::TextureFormat,
    pub(crate) samples: u32,
}

impl Target {
    pub(crate) fn new(view: &FrameView<'_>) -> Self {
        Self {
            color: view.color_format,
            depth: view.depth_format,
            samples: view.sample_count,
        }
    }
}

pub(crate) struct Pipelines {
    pub(crate) target: Target,
    pub(crate) floor: wgpu::RenderPipeline,
    pub(crate) blur: wgpu::RenderPipeline,
    pub(crate) fruit: wgpu::RenderPipeline,
    pub(crate) glass: wgpu::RenderPipeline,
    pub(crate) shadow: wgpu::RenderPipeline,
    pub(crate) reflection: wgpu::RenderPipeline,
}

impl Pipelines {
    pub(crate) fn new(gpu: &HookGpu<'_>, target: Target, resources: &Resources) -> Self {
        Self::build(gpu.device, gpu.pipeline_cache(), target, resources)
    }

    fn build(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        target: Target,
        resources: &Resources,
    ) -> Self {
        let module = device.create_shader_module(studio::module());
        let global = Some(&resources.global_layout);
        let floor = Stage {
            name: "studio cyclorama",
            vertex: studio::entry::FLOOR_VS,
            fragment: studio::entry::FLOOR_FS,
            layout: &[global, Some(&resources.shadow_layout)],
            mesh: false,
            cull: false,
            color: target.color,
            samples: target.samples,
            depth: Some((target.depth, wgpu::CompareFunction::Less)),
            blend: None,
        };
        let blur = Stage {
            name: "soften projected shadow",
            fragment: studio::entry::BLUR_FS,
            layout: &[global, Some(&resources.blur_layout)],
            color: SHADOW_FORMAT,
            samples: 1,
            depth: None,
            ..floor
        };
        let fruit = Stage {
            name: "drupelet shading",
            vertex: studio::entry::MESH_VS,
            fragment: studio::entry::BERRY_FS,
            layout: &[global],
            mesh: true,
            cull: true,
            color: target.color,
            samples: target.samples,
            depth: Some((target.depth, wgpu::CompareFunction::Less)),
            blend: None,
        };
        let glass = Stage {
            name: "polished glass refraction",
            fragment: studio::entry::GLASS_FS,
            layout: &[global, Some(&resources.scene_layout)],
            ..fruit
        };
        let maximum = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let shadow = Stage {
            name: "projected studio shadow",
            vertex: studio::entry::SHADOW_VS,
            fragment: studio::entry::SHADOW_FS,
            color: SHADOW_FORMAT,
            samples: 1,
            depth: None,
            cull: false,
            blend: Some(wgpu::BlendState {
                color: maximum,
                alpha: maximum,
            }),
            ..fruit
        };
        let reflection = Stage {
            name: "studio floor reflection",
            vertex: studio::entry::REFLECTION_VS,
            fragment: studio::entry::REFLECTION_FS,
            ..shadow
        };
        Self {
            target,
            blur: blur.create(device, cache, &module),
            floor: floor.create(device, cache, &module),
            fruit: fruit.create(device, cache, &module),
            glass: glass.create(device, cache, &module),
            shadow: shadow.create(device, cache, &module),
            reflection: reflection.create(device, cache, &module),
        }
    }
}

pub(crate) fn set_atlas_viewport(pass: &mut wgpu::RenderPass<'_>, reflection: bool) {
    let (top, height) = if reflection {
        (SHADOW_SIZE, REFLECTION_ROWS)
    } else {
        (0, SHADOW_SIZE)
    };
    pass.set_viewport(0.0, top as f32, SHADOW_SIZE as f32, height as f32, 0.0, 1.0);
}

#[derive(Clone, Copy)]
struct Stage<'a> {
    name: &'static str,
    vertex: &'static str,
    fragment: &'static str,
    layout: &'a [Option<&'a wgpu::BindGroupLayout>],
    mesh: bool,
    cull: bool,
    color: wgpu::TextureFormat,
    samples: u32,
    depth: Option<(wgpu::TextureFormat, wgpu::CompareFunction)>,
    blend: Option<wgpu::BlendState>,
}

impl Stage<'_> {
    fn create(
        self,
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
        module: &wgpu::ShaderModule,
    ) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(self.name),
            bind_group_layouts: self.layout,
            immediate_size: 0,
        });
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &VERTEX_ATTRIBUTES,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &INSTANCE_ATTRIBUTES,
            }),
        ];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.name),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(self.vertex),
                buffers: if self.mesh { &buffers } else { &[] },
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(self.fragment),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.color,
                    blend: self.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: self.cull.then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: self.depth.map(|(format, compare)| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: self.samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache,
        })
    }
}

pub(crate) fn upload_size<T: Pod>(slice: &[T]) -> u64 {
    std::mem::size_of_val(slice) as u64
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "requires a native GPU adapter"]
fn studio_pipelines_compile_on_device() {
    use exact_game_render::exact_gpu::block_on;
    exact_game_render::exact_gpu::shaders::set_shader(
        "studio",
        include_str!("../shaders/studio.wgsl").to_owned(),
        None,
    )
    .unwrap();
    let instance = wgpu::Instance::default();
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).unwrap();
    let (device, _queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let resources = Resources::new(&device);
    for samples in [1, 4] {
        let target = Target {
            color: wgpu::TextureFormat::Rgba16Float,
            depth: wgpu::TextureFormat::Depth32Float,
            samples,
        };
        let _pipelines = Pipelines::build(&device, None, target, &resources);
    }
}
