use playdqmj1_render::{
    DecodedMesh, DecodedTexture, DsPipeline, FilterMode, Mat4, SceneUniforms, bytemuck,
    upload_rgba_texture, wgpu,
};
use wasm_bindgen::JsValue;

#[derive(Debug)]
pub struct WasmGpuState {
    pub backend: String,
    pub adapter_name: String,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: DsPipeline,
    vertex_buffer: Option<wgpu::Buffer>,
    index_buffer: Option<wgpu::Buffer>,
    index_count: u32,
    texture_bind_group: Option<wgpu::BindGroup>,
}

impl WasmGpuState {
    pub async fn init(
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
        filter: FilterMode,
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
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: Vec::new(),
        };
        surface.configure(&device, &config);
        let pipeline = DsPipeline::new(&device, &queue, format, filter);
        Ok(Self {
            backend: format!("{:?}", info.backend),
            adapter_name: info.name,
            surface,
            device,
            queue,
            config,
            pipeline,
            vertex_buffer: None,
            index_buffer: None,
            index_count: 0,
            texture_bind_group: None,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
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
        self.texture_bind_group = tex.map(|img| {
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

    pub fn render(&self, mvp: Mat4) -> bool {
        let uniforms = SceneUniforms {
            mvp: mvp.to_cols_array_2d(),
            fog_color: [0.06, 0.1, 0.18, 1.0],
            fog_params: [15.0, 140.0, 1.0, 0.0],
            light_dir: [0.4, 0.8, 0.5, 0.0],
        };
        self.queue.write_buffer(
            &self.pipeline.uniform_buffer,
            0,
            bytemuck::bytes_of(&uniforms),
        );
        let (wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame)) = self.surface.get_current_texture()
        else {
            return false;
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ds_frame_encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ds_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.06,
                            g: 0.1,
                            b: 0.18,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            if let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer)
                && self.index_count > 0
            {
                let tex_bg = self
                    .texture_bind_group
                    .as_ref()
                    .unwrap_or(&self.pipeline.default_texture_bind_group);
                pass.set_pipeline(&self.pipeline.pipeline);
                pass.set_bind_group(0, &self.pipeline.uniform_bind_group, &[]);
                pass.set_bind_group(1, tex_bg, &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.index_count, 0, 0..1);
            }
        }
        self.queue.submit(core::iter::once(encoder.finish()));
        self.queue.present(frame);
        true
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
