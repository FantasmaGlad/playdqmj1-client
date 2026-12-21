pub mod anim;
pub mod math;
pub mod mesh;
pub mod pipeline;
pub mod texel;
pub mod timing;

pub use anim::{AnimClock, BonePose, Camera, FramePacing};
pub use bytemuck;
pub use math::{Mat4, Quat, Vec3};
pub use mesh::{
    DecodedMesh, Vertex, decode_gx_commands, decode_gx_commands_with_tex_size, decode_model_mesh,
    decode_model_mesh_with_tex_size,
};
pub use pipeline::{
    AdapterSummary, COLOR_TEXEL_BYTES, COLOR_TEXTURE_FORMAT, DEPTH_FORMAT, DEPTH_TEXEL_BYTES,
    DS_SHADER_WGSL, DepthTarget, DsPipeline, FilterMode, GpuTexture, SceneUniforms,
    create_depth_target, probe_adapter, select_present_mode, upload_rgba_texture,
};
pub use texel::{DecodedTexture, decode_texture};
pub use timing::{GpuTimer, timestamp_delta_ms};
pub use wgpu;
