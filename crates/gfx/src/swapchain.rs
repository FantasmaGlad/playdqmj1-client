use core::fmt;

#[derive(Debug)]
pub struct SwapchainFrame {
    pub texture: wgpu::Texture,
    window: Option<wgpu::SurfaceTexture>,
}

impl SwapchainFrame {
    pub const fn offscreen(texture: wgpu::Texture) -> Self {
        Self {
            texture,
            window: None,
        }
    }

    fn window(surface_texture: wgpu::SurfaceTexture) -> Self {
        Self {
            texture: surface_texture.texture.clone(),
            window: Some(surface_texture),
        }
    }

    pub fn present(self, queue: &wgpu::Queue) {
        if let Some(surface_texture) = self.window {
            queue.present(surface_texture);
        }
    }
}

#[derive(Debug)]
pub enum Acquired {
    Frame(SwapchainFrame),
    Suboptimal(SwapchainFrame),
    Skipped,
    Outdated,
    Lost,
    Invalid,
}

pub trait Swapchain: fmt::Debug {
    fn window_surface(&self) -> Option<&wgpu::Surface<'static>>;
    fn capabilities(&self, adapter: &wgpu::Adapter) -> wgpu::SurfaceCapabilities;
    fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration);
    fn acquire(&self) -> Acquired;
}

impl Swapchain for wgpu::Surface<'static> {
    fn window_surface(&self) -> Option<&wgpu::Surface<'static>> {
        Some(self)
    }

    fn capabilities(&self, adapter: &wgpu::Adapter) -> wgpu::SurfaceCapabilities {
        self.get_capabilities(adapter)
    }

    fn configure(&self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        Self::configure(self, device, config);
    }

    fn acquire(&self) -> Acquired {
        match self.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => {
                Acquired::Frame(SwapchainFrame::window(texture))
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                Acquired::Suboptimal(SwapchainFrame::window(texture))
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                Acquired::Skipped
            }
            wgpu::CurrentSurfaceTexture::Outdated => Acquired::Outdated,
            wgpu::CurrentSurfaceTexture::Lost => Acquired::Lost,
            wgpu::CurrentSurfaceTexture::Validation => Acquired::Invalid,
        }
    }
}
