pub mod camera;
pub mod context;
pub mod errors;
pub mod gpu_model;
pub mod math;
pub mod model;
pub mod overlay;
pub mod pipeline;
pub mod surface;
pub mod swapchain;
pub mod timing;

pub use bytemuck;
pub use camera::Camera;
pub use context::{AdapterChoice, AdapterSummary, ContextError, GpuContext, backend_id};
pub use errors::ErrorQueue;
pub use gpu_model::{DrawStats, GpuModel};
pub use math::{Mat4, Vec3};
pub use model::{
    Bounds, CullMode, Draw, IndexData, MaterialState, MaterialTextures, MeshError, ModelMesh,
    OPAQUE_ALPHA, Vertex, build_model_mesh, decode_material_textures,
};
pub use overlay::{MaskImage, OVERLAY_SHADER_WGSL, OverlayPipeline, OverlayVertex};
pub use pipeline::{
    COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT, DEPTH_FORMAT, DEPTH_TEXEL_BYTES, DS_SHADER_WGSL,
    DepthTarget, DsPipeline, FilterMode, MaterialUniforms, Phase, PipelineKey, SceneUniforms,
    VIEW_SLOTS,
};
pub use surface::{
    SurfaceCounters, SurfaceError, SurfaceFormat, WindowSurface, present_mode_id, select_format,
    select_present_mode,
};
pub use swapchain::{Acquired, Swapchain, SwapchainFrame};
pub use timing::{GpuTimer, PassEnds, TimingState, timestamp_delta_ms, timestamps_total_ms};
pub use wgpu;
