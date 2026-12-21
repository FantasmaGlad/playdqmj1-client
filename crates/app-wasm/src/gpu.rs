use playdqmj1_render::{
    DecodedMesh, DecodedTexture, DepthTarget, DsPipeline, FilterMode, GpuTexture, GpuTimer, Mat4,
    SceneUniforms, bytemuck, create_depth_target, select_present_mode, upload_rgba_texture, wgpu,
};
use playdqmj1_ui::{DrawStats, GpuMemoryStats, GpuTimingState};
use wasm_bindgen::JsValue;

#[derive(Debug)]
pub struct WasmGpuState {
    pub backend: String,
    pub adapter_name: String,
    surface: wgpu::Surface<'static>,
    caps: wgpu::SurfaceCapabilities,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth: DepthTarget,
    pipeline: DsPipeline,
    vertex_buffer: Option<wgpu::Buffer>,
    index_buffer: Option<wgpu::Buffer>,
    index_count: u32,
    model_texture: Option<GpuTexture>,
    timer: Option<GpuTimer>,
}

impl WasmGpuState {
    pub async fn init(
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
        filter: FilterMode,
        vsync_unlocked: bool,
    ) -> Result<Self, JsValue> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|err| JsValue::from_str(&format!("surface error: {err}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|err| JsValue::from_str(&format!("adapter error: {err}")))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("playdqmj1_wasm_device"),
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                required_limits: wgpu::Limits::downlevel_webgl2_defaults(),
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(|err| JsValue::from_str(&format!("device error: {err}")))?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .first()
            .copied()
            .unwrap_or(wgpu::TextureFormat::Rgba8UnormSrgb);
        let safe_w = width.max(1);
        let safe_h = height.max(1);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: safe_w,
            height: safe_h,
            present_mode: select_present_mode(&caps, vsync_unlocked),
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);
        let depth = create_depth_target(&device, safe_w, safe_h);
        let pipeline = DsPipeline::new(&device, &queue, format, filter);
        let timer = GpuTimer::new(&device, &queue);
        Ok(Self {
            backend: format!("{:?}", info.backend),
            adapter_name: info.name,
            surface,
            caps,
            device,
            queue,
            config,
            depth,
            pipeline,
            vertex_buffer: None,
            index_buffer: None,
            index_count: 0,
            model_texture: None,
            timer,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let safe_w = width.max(1);
        let safe_h = height.max(1);
        if self.config.width == safe_w && self.config.height == safe_h {
            return;
        }
        self.config.width = safe_w;
        self.config.height = safe_h;
        self.surface.configure(&self.device, &self.config);
        self.depth = create_depth_target(&self.device, safe_w, safe_h);
    }

    pub fn set_vsync_unlocked(&mut self, unlocked: bool) {
        self.config.present_mode = select_present_mode(&self.caps, unlocked);
        self.surface.configure(&self.device, &self.config);
    }

    pub fn upload_mesh(
        &mut self,
        mesh: &DecodedMesh,
        tex: Option<&DecodedTexture>,
        filter: FilterMode,
    ) {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            self.vertex_buffer = None;
            self.index_buffer = None;
            self.index_count = 0;
            self.model_texture = None;
            return;
        }
        let vbuf = create_uploaded_buffer(
            &self.device,
            &self.queue,
            "ds_vbuf",
            bytemuck::cast_slice(&mesh.vertices),
            wgpu::BufferUsages::VERTEX,
        );
        let ibuf = create_uploaded_buffer(
            &self.device,
            &self.queue,
            "ds_ibuf",
            bytemuck::cast_slice(&mesh.indices),
            wgpu::BufferUsages::INDEX,
        );
        self.vertex_buffer = Some(vbuf);
        self.index_buffer = Some(ibuf);
        self.index_count = mesh.indices.len() as u32;
        self.model_texture = tex.map(|img| {
            upload_rgba_texture(
                &self.device,
                &self.queue,
                &self.pipeline.texture_layout,
                img.width,
                img.height,
                &img.rgba,
                filter,
            )
        });
    }

    pub fn render(&mut self, mvp: Mat4) -> Option<DrawStats> {
        if let Some(timer) = self.timer.as_mut() {
            timer.collect();
        }
        self.write_uniforms(mvp);
        let (wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame)) = self.surface.get_current_texture()
        else {
            return None;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ds_frame_encoder"),
            });
        let stats = self.encode_pass(&mut encoder, &view);
        if let Some(timer) = self.timer.as_ref() {
            timer.resolve(&mut encoder);
        }
        self.queue.submit(core::iter::once(encoder.finish()));
        self.queue.present(frame);
        Some(stats)
    }

    pub fn gpu_ms(&self) -> Option<f32> {
        self.timer.as_ref().and_then(GpuTimer::last_ms)
    }

    pub fn timing_state(&self) -> GpuTimingState {
        match self.timer.as_ref() {
            None => GpuTimingState::Unsupported,
            Some(timer) if timer.last_ms().is_some() => GpuTimingState::Measured,
            Some(_) => GpuTimingState::Pending,
        }
    }

    pub fn memory(&self) -> GpuMemoryStats {
        let buffers = [
            Some(&self.pipeline.uniform_buffer),
            self.vertex_buffer.as_ref(),
            self.index_buffer.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(wgpu::Buffer::size)
        .sum::<u64>();
        let model_texture = self.model_texture.as_ref().map_or(0, |t| t.bytes);
        let timer = self.timer.as_ref().map_or(0, GpuTimer::allocated_bytes);
        GpuMemoryStats {
            textures: 2 + u32::from(self.model_texture.is_some()),
            allocated_bytes: buffers
                + self.pipeline.default_texture.bytes
                + model_texture
                + self.depth.bytes
                + timer,
        }
    }

    fn write_uniforms(&self, mvp: Mat4) {
        let uniforms = SceneUniforms {
            mvp: mvp.to_cols_array_2d(),
            fog_color: [0.96, 0.96, 0.96, 1.0],
            fog_params: [150.0, 900.0, 0.0, 0.0],
            light_dir: [0.45, 0.85, 0.55, 0.0],
        };
        self.queue.write_buffer(
            &self.pipeline.uniform_buffer,
            0,
            bytemuck::bytes_of(&uniforms),
        );
    }

    fn encode_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
    ) -> DrawStats {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds_render_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.96,
                        g: 0.96,
                        b: 0.96,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes: self.timer.as_ref().and_then(GpuTimer::pass_writes),
            multiview_mask: None,
        });
        let mut stats = DrawStats::default();
        if let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer)
            && self.index_count > 0
        {
            let tex_bg = self
                .model_texture
                .as_ref()
                .map_or(&self.pipeline.default_texture.bind_group, |t| &t.bind_group);
            pass.set_pipeline(&self.pipeline.pipeline);
            pass.set_bind_group(0, &self.pipeline.uniform_bind_group, &[]);
            pass.set_bind_group(1, tex_bg, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.index_count, 0, 0..1);
            stats.draw_calls += 1;
            stats.triangles += self.index_count / 3;
        }
        stats
    }
}

fn create_uploaded_buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    data: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    let aligned_size = ((data.len() as u64 + 3) & !3).max(4);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: aligned_size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, data);
    buffer
}
