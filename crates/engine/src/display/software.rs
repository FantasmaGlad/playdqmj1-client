use core::cell::RefCell;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{Acquired, AdapterChoice, MaskImage, Swapchain, SwapchainFrame, wgpu};

use super::{Display, DisplayConfig};
use crate::scene::{Cameras, Light, Scene, SceneParams};
use crate::windows::SurfaceSource;

#[derive(Debug, Default)]
struct Offscreen(RefCell<Option<wgpu::Texture>>);

impl Swapchain for Offscreen {
    fn window_surface(&self) -> Option<&wgpu::Surface<'static>> {
        None
    }

    fn capabilities(&self, _: &wgpu::Adapter) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats: vec![wgpu::TextureFormat::Rgba8Unorm],
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            ..wgpu::SurfaceCapabilities::default()
        }
    }

    fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: config.usage,
            view_formats: &config.view_formats,
            texture_binding_view_dimension: None,
        });
        self.0.replace(Some(texture));
    }

    fn acquire(&self) -> Acquired {
        let texture = self.0.borrow();
        texture.as_ref().map_or(Acquired::Skipped, |texture| {
            Acquired::Frame(SwapchainFrame::offscreen(texture.clone()))
        })
    }
}

pub const CONFIG: DisplayConfig = DisplayConfig {
    adapter: AdapterChoice::Software,
    unlocked: false,
};

pub fn atlas() -> MaskImage {
    MaskImage {
        width: 8,
        height: 8,
        coverage: vec![255; 64],
    }
}

pub fn finished<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

pub fn display(size: (u32, u32)) -> Result<Display, String> {
    let source = SurfaceSource::new(|_| Ok(Box::new(Offscreen::default())));
    let opened = finished(Display::create(source, size, CONFIG, &atlas()));
    opened.map_err(|err| err.to_string())
}

pub const fn empty_scene() -> Scene {
    Scene {
        instances: Vec::new(),
        cameras: Cameras {
            top: None,
            bottom: None,
        },
        params: SceneParams {
            clear: [0.0; 3],
            fog: None,
            lights: [Light::OFF; 4],
        },
    }
}
