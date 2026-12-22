pub mod camera;
pub mod context;
pub mod draw_order;
pub mod errors;
pub mod gpu_model;
pub mod gpu_texture;
pub mod math;
pub mod model;
pub mod model_cache;
pub mod overlay;
pub mod palette;
pub mod pipeline;
pub mod present;
pub mod surface;
pub mod swapchain;
pub mod targets;
pub mod timing;
pub mod upscale;

pub use bytemuck;
pub use camera::Camera;
pub use context::{
    AdapterChoice, AdapterSummary, ContextError, GpuContext, SystemDisplay, backend_id,
};
pub use draw_order::GpuDraw;
pub use errors::ErrorQueue;
pub use gpu_model::{DrawStats, GpuModel, UpscaleBudget};
pub use gpu_texture::{GpuTexture, TextureCache, TextureKey, UpscaledKey};
pub use math::{Mat4, Vec3};
pub use model::{
    AddressMode, Bounds, CullMode, Draw, Joint, MAX_MODEL_COMMANDS, MAX_MODEL_MATRICES,
    MAX_MODEL_TEXELS, MAX_MODEL_VERTICES, MAX_SKELETON_OPERATIONS, MaterialState, MaterialTexture,
    MaterialTextures, MeshError, ModelMesh, OPAQUE_ALPHA, Palette, Skeleton, SkeletonBuilder,
    TextureId, TextureSource, Vertex, build_model_mesh, decode_material_textures,
};
pub use model_cache::{ModelCache, ModelId};
pub use overlay::{MaskImage, OVERLAY_SHADER_WGSL, OverlayLayer, OverlayPipeline, OverlayQuad};
pub use palette::PaletteBuffer;
pub use pipeline::{
    COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT, DEPTH_FORMAT, DEPTH_TEXEL_BYTES, DS_SHADER_WGSL,
    DsPipeline, FilterMode, MaterialUniforms, Phase, PipelineKey, SceneUniforms, VIEW_SLOTS,
};
pub use present::{PRESENT_SHADER_WGSL, PortionedPicture, PresentPipeline, Scaling, portion_of};
pub use surface::{
    FRAME_LATENCY, SurfaceCounters, SurfaceError, SurfaceFormat, WindowSurface, present_mode_id,
    select_format, select_present_mode,
};
pub use swapchain::{Acquired, Swapchain, SwapchainFrame};
pub use targets::{MSAA_SAMPLES, SceneTarget, TargetSpec, supports_multisampling};
pub use timing::{
    GpuTimer, IntervalTimer, PassEnds, TimingState, timestamp_delta_ms, timestamps_total_ms,
};
pub use upscale::{UPSCALE_SHADER_WGSL, UpscaledSize, Upscaler};
pub use wgpu;
