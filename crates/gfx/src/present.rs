pub const PRESENT_SHADER_WGSL: &str = include_str!("present.wgsl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaling {
    Nearest,
    Linear,
}

const PORTION_BYTES: u64 = size_of::<[f32; 4]>() as u64;

pub fn portion_of((width, height): (u32, u32), drawn: (u32, u32)) -> [f32; 4] {
    let along = |drawn: u32, whole: u32| {
        let (drawn, whole) = (drawn as f32, whole as f32);
        let hidden = whole - drawn;
        (hidden / whole, (hidden + 0.5) / whole)
    };
    let (across, down) = (along(drawn.0, width), along(drawn.1, height));
    [across.0, down.0, across.1, down.1]
}

#[derive(Debug)]
pub struct PortionedPicture {
    group: wgpu::BindGroup,
    portion: wgpu::Buffer,
}

impl PortionedPicture {
    pub fn show(&self, queue: &wgpu::Queue, whole: (u32, u32), drawn: (u32, u32)) {
        let portion = portion_of(whole, drawn);
        queue.write_buffer(&self.portion, 0, bytemuck::bytes_of(&portion));
    }

    pub const fn group(&self) -> &wgpu::BindGroup {
        &self.group
    }
}

#[derive(Debug)]
pub struct PresentPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    nearest: wgpu::Sampler,
    linear: wgpu::Sampler,
    whole: wgpu::Buffer,
}

impl PresentPipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self::with_shader(device, format, PRESENT_SHADER_WGSL)
    }

    pub fn with_shader(device: &wgpu::Device, format: wgpu::TextureFormat, shader: &str) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("present_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: core::num::NonZeroU64::new(PORTION_BYTES),
                    },
                    count: None,
                },
            ],
        });
        let sampler = |label, filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                mag_filter: filter,
                min_filter: filter,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        Self {
            pipeline: render_pipeline(device, &layout, format, shader),
            layout,
            nearest: sampler("present_nearest", wgpu::FilterMode::Nearest),
            linear: sampler("present_linear", wgpu::FilterMode::Linear),
            whole: portion_buffer(device),
        }
    }

    pub fn bind(
        &self,
        device: &wgpu::Device,
        picture: &wgpu::TextureView,
        scaling: Scaling,
    ) -> wgpu::BindGroup {
        self.bind_sampled(device, picture, self.sampler(scaling))
    }

    pub fn bind_portion(
        &self,
        device: &wgpu::Device,
        picture: &wgpu::TextureView,
        scaling: Scaling,
    ) -> PortionedPicture {
        let portion = portion_buffer(device);
        PortionedPicture {
            group: self.group(device, picture, self.sampler(scaling), &portion),
            portion,
        }
    }

    const fn sampler(&self, scaling: Scaling) -> &wgpu::Sampler {
        match scaling {
            Scaling::Nearest => &self.nearest,
            Scaling::Linear => &self.linear,
        }
    }

    pub fn bind_sampled(
        &self,
        device: &wgpu::Device,
        picture: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        self.group(device, picture, sampler, &self.whole)
    }

    fn group(
        &self,
        device: &wgpu::Device,
        picture: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        portion: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present_bg"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(picture),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: portion.as_entire_binding(),
                },
            ],
        })
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, picture: &wgpu::BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, picture, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn portion_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("present_portion"),
        size: PORTION_BYTES,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    shader: &str,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("present_shader"),
        source: wgpu::ShaderSource::Wgsl(shader.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("present_pipeline_layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("present_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    })
}
