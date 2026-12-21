pub mod anim;
pub mod context;
pub mod gpu_model;
pub mod math;
pub mod model;
pub mod overlay;
pub mod pipeline;
pub mod surface;
pub mod timing;

pub use anim::{AnimClock, BonePose, Camera, FramePacing};
pub use bytemuck;
pub use context::{AdapterSummary, ContextError, GpuContext};
pub use gpu_model::{DrawStats, GpuModel};
pub use math::{Mat4, Quat, Vec3};
pub use model::{
    Bounds, Draw, IndexData, MaterialState, MaterialTextures, MeshError, ModelMesh, Vertex,
    build_model_mesh, decode_material_textures,
};
pub use overlay::{MaskImage, OVERLAY_SHADER_WGSL, OverlayPipeline, OverlayVertex};
pub use pipeline::{
    COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT, DEPTH_FORMAT, DEPTH_TEXEL_BYTES, DS_SHADER_WGSL,
    DepthTarget, DsPipeline, FilterMode, SceneUniforms, VIEW_SLOTS,
};
pub use surface::{SurfaceCounters, SurfaceError, WindowSurface, select_present_mode};
pub use timing::{GpuTimer, timestamp_delta_ms};
pub use wgpu;
