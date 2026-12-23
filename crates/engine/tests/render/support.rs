use core::cell::{Cell, RefCell};
use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, Waker};
use std::collections::VecDeque;
use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayConfig, FrameStats, Overlays, Session, SurfaceSource, ToolScene,
};
use playdqmj1_gfx::{
    Acquired, AdapterChoice, GpuContext, MaskImage, Swapchain, SwapchainFrame, wgpu,
};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Lost,
    Invalid,
    Outdated,
    Skipped,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub faults: RefCell<VecDeque<Fault>>,
    pub refused_openings: Cell<u32>,
    pub openings: Cell<u32>,
    pub suboptimal: Cell<bool>,
    pub acquisitions: Cell<u32>,
    pub configurations: Cell<u32>,
    pub present_modes: RefCell<Vec<wgpu::PresentMode>>,
    pub texture: RefCell<Option<wgpu::Texture>>,
    pub format: Cell<Option<wgpu::TextureFormat>>,
    pub alpha: Cell<Option<wgpu::CompositeAlphaMode>>,
}

#[derive(Debug)]
struct SimulatedSwapchain(Rc<Screen>);

impl Swapchain for SimulatedSwapchain {
    fn window_surface(&self) -> Option<&wgpu::Surface<'static>> {
        None
    }

    fn capabilities(&self, _: &wgpu::Adapter) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats: vec![self.0.format.get().unwrap_or(FORMAT)],
            present_modes: [wgpu::PresentMode::Fifo]
                .into_iter()
                .chain(self.0.present_modes.borrow().iter().copied())
                .collect(),
            alpha_modes: vec![
                wgpu::CompositeAlphaMode::PreMultiplied,
                wgpu::CompositeAlphaMode::Opaque,
            ],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
            ..wgpu::SurfaceCapabilities::default()
        }
    }

    fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("simulated_swapchain"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: config.usage | wgpu::TextureUsages::COPY_SRC,
            view_formats: &config.view_formats,
            texture_binding_view_dimension: None,
        });
        self.0.texture.replace(Some(texture));
        self.0.alpha.set(Some(config.alpha_mode));
        self.0.configurations.set(self.0.configurations.get() + 1);
    }

    fn acquire(&self) -> Acquired {
        self.0.acquisitions.set(self.0.acquisitions.get() + 1);
        match self.0.faults.borrow_mut().pop_front() {
            Some(Fault::Lost) => Acquired::Lost,
            Some(Fault::Invalid) => Acquired::Invalid,
            Some(Fault::Outdated) => Acquired::Outdated,
            Some(Fault::Skipped) => Acquired::Skipped,
            None => match self.0.texture.borrow().as_ref() {
                Some(texture) => {
                    let frame = SwapchainFrame::offscreen(texture.clone());
                    if self.0.suboptimal.get() {
                        Acquired::Suboptimal(frame)
                    } else {
                        Acquired::Frame(frame)
                    }
                }
                None => Acquired::Invalid,
            },
        }
    }
}

pub fn swapchain(screen: &Rc<Screen>) -> Box<dyn Swapchain> {
    Box::new(SimulatedSwapchain(Rc::clone(screen)))
}

pub fn source(screen: &Rc<Screen>) -> SurfaceSource {
    let screen = Rc::clone(screen);
    SurfaceSource::new(move |_| {
        screen.openings.set(screen.openings.get() + 1);
        let refused = screen.refused_openings.get();
        if refused > 0 {
            screen.refused_openings.set(refused - 1);
            return Err(String::from("refused by the test"));
        }
        Ok(swapchain(&screen))
    })
}

pub fn finish<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

pub fn software() -> Result<GpuContext, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request = GpuContext::request_adapter(instance, None, AdapterChoice::Software);
    finish(request).map_err(|err| err.to_string())
}

pub fn atlas() -> MaskImage {
    MaskImage {
        width: 8,
        height: 8,
        coverage: vec![255; 64],
    }
}

pub const CONFIG: DisplayConfig = DisplayConfig {
    adapter: AdapterChoice::Software,
    unlocked: false,
};

pub fn display(screen: &Rc<Screen>, size: (u32, u32)) -> Result<Display, String> {
    finish(Display::create(source(screen), size, CONFIG, &atlas())).map_err(|err| err.to_string())
}

pub fn draw(display: &mut Display, session: &Session) -> FrameStats {
    ToolScene::default().render(display, session, Overlays::default())
}

#[derive(Debug)]
pub struct Picture {
    pub width: u32,
    pub pixels: Vec<[u8; 4]>,
}

impl Picture {
    pub fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let [red, green, blue, _] = self.pixels[(y * self.width + x) as usize];
        [red, green, blue]
    }
}

pub fn picture(display: &Display, screen: &Screen) -> Result<Picture, String> {
    picture_of(display.context().ok_or("no gpu device")?, screen)
}

pub fn picture_of(ctx: &GpuContext, screen: &Screen) -> Result<Picture, String> {
    let texture = screen.texture.borrow();
    let texture = texture.as_ref().ok_or("no picture")?;
    let (width, height) = (texture.width(), texture.height());
    let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("picture"),
        size: u64::from(row) * u64::from(height),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        texture.size(),
    );
    ctx.queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |_| {});
    ctx.device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|err| err.to_string())?;
    let bytes = buffer.get_mapped_range(..).map_err(|err| err.to_string())?;
    let pixels = bytes
        .chunks_exact(row as usize)
        .flat_map(|line| line[..(width * 4) as usize].as_chunks::<4>().0)
        .copied()
        .collect();
    Ok(Picture { width, pixels })
}
