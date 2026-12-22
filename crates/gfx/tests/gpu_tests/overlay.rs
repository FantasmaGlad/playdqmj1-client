use playdqmj1_gfx::{GpuContext, MaskImage, OverlayLayer, OverlayPipeline, OverlayQuad, wgpu};

use crate::software;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const WIDTH: u32 = 128;
const HEIGHT: u32 = 64;
const CELL: u32 = 4;
const COLUMNS: u32 = WIDTH / CELL;
const BLACK: [u8; 4] = [0, 0, 0, 255];
const CORNER: [[bool; 4]; 4] = [
    [true, true, true, true],
    [true, false, false, false],
    [true, false, false, false],
    [true, false, false, true],
];

fn atlas() -> MaskImage {
    let corner = CORNER.as_flattened().iter();
    let coverage = corner.map(|set| if *set { 0xFF } else { 0 }).collect();
    MaskImage {
        width: CELL,
        height: CELL,
        coverage,
    }
}

fn quad(cell: u32, red: u8) -> OverlayQuad {
    let (column, row) = (cell % COLUMNS, cell / COLUMNS);
    let size = CELL as i16;
    OverlayQuad {
        rect: [(column * CELL) as i16, (row * CELL) as i16, size, size],
        texels: [0, 0, CELL as u8, CELL as u8],
        color: [red, 255 - red, (cell % 251) as u8, 255],
    }
}

fn expected(quads: &[OverlayQuad]) -> Vec<[u8; 4]> {
    let mut pixels = vec![BLACK; (WIDTH * HEIGHT) as usize];
    for quad in quads {
        let [left, top, ..] = quad.rect.map(|side| side as usize);
        for (y, line) in CORNER.iter().enumerate() {
            for (x, _) in line.iter().enumerate().filter(|(_, set)| **set) {
                pixels[(top + y) * WIDTH as usize + left + x] = quad.color;
            }
        }
    }
    pixels
}

struct Canvas {
    ctx: GpuContext,
    pipeline: OverlayPipeline,
    layer: OverlayLayer,
    texture: wgpu::Texture,
    readback: wgpu::Buffer,
}

impl Canvas {
    fn new() -> Result<Self, String> {
        let ctx = software()?;
        let pipeline = OverlayPipeline::new(&ctx, FORMAT, &atlas());
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("canvas"),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(WIDTH * HEIGHT * 4),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            layer: pipeline.layer(&ctx.device),
            ctx,
            pipeline,
            texture,
            readback,
        })
    }

    fn prepare(&mut self, quads: &[OverlayQuad], size: (u32, u32)) {
        self.layer.prepare(&self.ctx, quads, size);
    }

    fn draw(&mut self, quads: &[OverlayQuad]) -> Result<Vec<[u8; 4]>, String> {
        self.prepare(quads, (WIDTH, HEIGHT));
        let device = &self.ctx.device;
        let view = self
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
            multiview_mask: None,
        });
        let triangles = self.layer.draw(&mut pass, &self.pipeline);
        drop(pass);
        assert_eq!(triangles as usize, quads.len() * 2);
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(WIDTH * 4),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.ctx.queue.submit([encoder.finish()]);
        self.readback.map_async(wgpu::MapMode::Read, .., |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| err.to_string())?;
        let bytes = self.readback.get_mapped_range(..);
        let pixels = bytes.map(|bytes| bytes.as_chunks::<4>().0.to_vec());
        self.readback.unmap();
        pixels.map_err(|err| err.to_string())
    }
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn every_change_of_the_quads_reaches_the_picture() -> Result<(), String> {
    let mut canvas = Canvas::new()?;
    let few: Vec<OverlayQuad> = (0..4).map(|cell| quad(cell, 200)).collect();
    let mut one_changed = few.clone();
    one_changed[2] = quad(40, 90);
    let grown: Vec<OverlayQuad> = one_changed
        .iter()
        .copied()
        .chain((100..400).map(|cell| quad(cell, 30)))
        .collect();
    let mut last_changed = grown.clone();
    last_changed[303] = quad(511, 250);
    for (step, quads) in [
        ("first quads", few.as_slice()),
        ("one quad changed", &one_changed),
        ("past the first capacity", &grown),
        ("last quad changed", &last_changed),
        ("fewer quads", &last_changed[..3]),
        ("no quad", &[]),
        ("quads again", &grown),
    ] {
        assert!(canvas.draw(quads)? == expected(quads), "{step}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn the_same_quads_follow_another_size_of_the_window() -> Result<(), String> {
    let mut canvas = Canvas::new()?;
    let quads: Vec<OverlayQuad> = (0..40).map(|cell| quad(cell, 200)).collect();
    for size in [(WIDTH / 2, HEIGHT / 2), (WIDTH, HEIGHT / 4), (900, 700)] {
        canvas.prepare(&quads, size);
        assert!(canvas.draw(&quads)? == expected(&quads), "{size:?}");
    }
    Ok(())
}
