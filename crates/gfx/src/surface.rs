use crate::context::GpuContext;
use crate::pipeline::{DepthTarget, create_depth_target};
use crate::swapchain::{Acquired, Swapchain, SwapchainFrame};

const ACQUIRE_ATTEMPTS: u32 = 2;
const SUBOPTIMAL_INTERVAL_MS: f32 = 1_000.0;
const DS_FORMATS: [wgpu::TextureFormat; 2] = [
    wgpu::TextureFormat::Bgra8Unorm,
    wgpu::TextureFormat::Rgba8Unorm,
];
const ENCODED_FORMATS: [wgpu::TextureFormat; 2] = [
    wgpu::TextureFormat::Bgra8UnormSrgb,
    wgpu::TextureFormat::Rgba8UnormSrgb,
];
const DEEP_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgb10a2Unorm;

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
    view_format: wgpu::TextureFormat,
    depth: DepthTarget,
    suboptimal: bool,
    since_configured_ms: f32,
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

pub const fn present_mode_id(mode: wgpu::PresentMode) -> &'static str {
    match mode {
        wgpu::PresentMode::Fifo => "fifo",
        wgpu::PresentMode::FifoRelaxed => "fifo_relaxed",
        wgpu::PresentMode::Immediate => "immediate",
        wgpu::PresentMode::Mailbox => "mailbox",
        wgpu::PresentMode::AutoVsync => "auto_vsync",
        wgpu::PresentMode::AutoNoVsync => "auto_no_vsync",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceFormat {
    pub storage: wgpu::TextureFormat,
    pub view: wgpu::TextureFormat,
}

pub fn select_format(formats: &[wgpu::TextureFormat], can_view: bool) -> Option<SurfaceFormat> {
    let exposed = |format: &wgpu::TextureFormat| formats.contains(format);
    let direct = |format| SurfaceFormat {
        storage: format,
        view: format,
    };
    let encoded = ENCODED_FORMATS.into_iter().find(exposed);
    DS_FORMATS
        .into_iter()
        .find(exposed)
        .map(direct)
        .or_else(|| {
            encoded.filter(|_| can_view).map(|storage| SurfaceFormat {
                storage,
                view: storage.remove_srgb_suffix(),
            })
        })
        .or_else(|| exposed(&DEEP_FORMAT).then(|| direct(DEEP_FORMAT)))
}

impl WindowSurface {
    pub fn new(
        ctx: &GpuContext,
        swapchain: Box<dyn Swapchain>,
        width: u32,
        height: u32,
        unlocked: bool,
    ) -> Result<Self, String> {
        let caps = swapchain.capabilities(&ctx.adapter);
        let downlevel = ctx.adapter.get_downlevel_capabilities().flags;
        let can_view = downlevel.contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let format = select_format(&caps.formats, can_view)
            .ok_or_else(|| format!("no usable surface format among {:?}", caps.formats))?;
        let alpha_mode = [wgpu::CompositeAlphaMode::Opaque]
            .iter()
            .chain(&caps.alpha_modes)
            .copied()
            .find(|mode| caps.alpha_modes.contains(mode))
            .ok_or("the surface exposes no alpha mode")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: format.storage,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            present_mode: select_present_mode(&caps, unlocked),
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: if format.view == format.storage {
                Vec::new()
            } else {
                vec![format.view]
            },
        };
        swapchain.configure(&ctx.device, &config);
        let depth = create_depth_target(&ctx.device, config.width, config.height);
        Ok(Self {
            swapchain,
            frame: None,
            caps,
            config,
            view_format: format.view,
            depth,
            suboptimal: false,
            since_configured_ms: 0.0,
            empty: width == 0 || height == 0,
            counters: SurfaceCounters::default(),
        })
    }

    pub const fn format(&self) -> wgpu::TextureFormat {
        self.view_format
    }

    pub fn format_note(&self) -> Option<String> {
        let storage = self.config.format;
        (!DS_FORMATS.contains(&storage)).then(|| {
            let view = self.view_format;
            format!("surface format {storage:?} written as {view:?}")
        })
    }

    pub const fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    pub fn unlocked_mode(&self) -> Option<wgpu::PresentMode> {
        Some(select_present_mode(&self.caps, true)).filter(|mode| *mode != wgpu::PresentMode::Fifo)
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

    pub fn acquire(&mut self, ctx: &GpuContext, elapsed_ms: f32) -> Result<(), SurfaceError> {
        if self.empty || self.frame.is_some() {
            return Ok(());
        }
        self.since_configured_ms += elapsed_ms.max(0.0);
        if self.suboptimal && self.since_configured_ms >= SUBOPTIMAL_INTERVAL_MS {
            self.reconfigure(ctx);
        }
        for _ in 0..ACQUIRE_ATTEMPTS {
            match self.swapchain.acquire() {
                Acquired::Frame(frame) => {
                    self.frame = Some(frame);
                    return Ok(());
                }
                Acquired::Suboptimal(frame) => {
                    self.suboptimal = true;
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

    pub const fn has_frame(&self) -> bool {
        self.frame.is_some()
    }

    pub const fn take_frame(&mut self) -> Option<SwapchainFrame> {
        self.frame.take()
    }

    fn reconfigure(&mut self, ctx: &GpuContext) {
        self.frame = None;
        self.swapchain.configure(&ctx.device, &self.config);
        self.suboptimal = false;
        self.since_configured_ms = 0.0;
        self.counters.reconfigured += 1;
    }
}
