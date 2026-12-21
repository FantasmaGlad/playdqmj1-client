use playdqmj1_engine::DisplayError;
use playdqmj1_gfx::wgpu;

pub fn canvas_surface(
    instance: &wgpu::Instance,
    canvas: &web_sys::HtmlCanvasElement,
) -> Result<wgpu::Surface<'static>, DisplayError> {
    instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
        .map_err(|err| DisplayError::Surface(err.to_string()))
}

pub fn module_memory_bytes() -> Option<u64> {
    let pages = core::arch::wasm32::memory_size(0);
    Some(u64::try_from(pages).ok()? * 65_536)
}
