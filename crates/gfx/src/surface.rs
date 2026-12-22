use crate::context::GpuContext;
use crate::pipeline::{DepthTarget, create_depth_target};
use crate::swapchain::{Acquired, Swapchain, SwapchainFrame};

const ACQUIRE_ATTEMPTS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceError {
    Lost,
    Validation,
}

impl core::fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Lost => f.write_str("surface lost"),
            Self::Validation => f.write_str("surface validation error"),
        }
    }
}

impl core::error::Error for SurfaceError {}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SurfaceCounters {
    pub skipped: u32,
    pub reconfigured: u32,
}

#[derive(Debug)]
pub struct WindowSurface {
    swapchain: Box<dyn Swapchain>,
    frame: Option<SwapchainFrame>,
    caps: wgpu::SurfaceCapabilities,
    config: wgpu::SurfaceConfiguration,
    depth: DepthTarget,
    stale: bool,
    empty: bool,
    pub counters: SurfaceCounters,
}

pub fn select_present_mode(caps: &wgpu::SurfaceCapabilities, unlocked: bool) -> wgpu::PresentMode {
    if unlocked {
        for mode in [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox] {
            if caps.present_modes.contains(&mode) {
                return mode;
            }
        }
    }
    wgpu::PresentMode::Fifo
}

fn linear_format(caps: &wgpu::SurfaceCapabilities) -> Option<wgpu::TextureFormat> {
    caps.formats
        .iter()
        .copied()
        .find(|format| *format == format.remove_srgb_suffix())
        .or_else(|| caps.formats.first().copied())
}

impl WindowSurface {
    pub fn new(
        ctx: &GpuContext,
        swapchain: Box<dyn Swapchain>,
        width: u32,
        height: u32,
        unlocked: bool,
    ) -> Option<Self> {
        let caps = swapchain.capabilities(&ctx.adapter);
        let format = linear_format(&caps)?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes.first().copied()?
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            present_mode: select_present_mode(&caps, unlocked),
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: Vec::new(),
        };
        swapchain.configure(&ctx.device, &config);
        let depth = create_depth_target(&ctx.device, config.width, config.height);
        Some(Self {
            swapchain,
            frame: None,
            caps,
            config,
            depth,
            stale: false,
            empty: width == 0 || height == 0,
            counters: SurfaceCounters::default(),
        })
    }

    pub const fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub const fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub const fn depth(&self) -> &DepthTarget {
        &self.depth
    }

    pub fn resize(&mut self, ctx: &GpuContext, width: u32, height: u32) {
        self.empty = width == 0 || height == 0;
        if self.empty {
            return;
        }
        if (self.config.width, self.config.height) == (width, height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.reconfigure(ctx);
        self.depth = create_depth_target(&ctx.device, width, height);
    }

    pub fn set_unlocked(&mut self, ctx: &GpuContext, unlocked: bool) {
        let mode = select_present_mode(&self.caps, unlocked);
        if mode != self.config.present_mode {
            self.config.present_mode = mode;
            self.reconfigure(ctx);
        }
    }

    pub fn acquire(&mut self, ctx: &GpuContext) -> Result<(), SurfaceError> {
        if self.empty || self.frame.is_some() {
            return Ok(());
        }
        if self.stale {
            self.reconfigure(ctx);
        }
        for _ in 0..ACQUIRE_ATTEMPTS {
            match self.swapchain.acquire() {
                Acquired::Frame(frame) => {
                    self.frame = Some(frame);
                    return Ok(());
                }
                Acquired::Suboptimal(frame) => {
                    self.stale = true;
                    self.frame = Some(frame);
                    return Ok(());
                }
                Acquired::Skipped => break,
                Acquired::Outdated => self.reconfigure(ctx),
                Acquired::Lost => return Err(SurfaceError::Lost),
                Acquired::Invalid => return Err(SurfaceError::Validation),
            }
        }
        self.counters.skipped += 1;
        Ok(())
    }

    pub const fn take_frame(&mut self) -> Option<SwapchainFrame> {
        self.frame.take()
    }

    fn reconfigure(&mut self, ctx: &GpuContext) {
        self.frame = None;
        self.swapchain.configure(&ctx.device, &self.config);
        self.stale = false;
        self.counters.reconfigured += 1;
    }
}
