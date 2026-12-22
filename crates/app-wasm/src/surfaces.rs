use playdqmj1_engine::SurfaceSource;
use playdqmj1_gfx::wgpu;

pub fn canvas_source(canvas: web_sys::HtmlCanvasElement) -> SurfaceSource {
    SurfaceSource::new(move |instance| {
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|err| err.to_string())?;
        Ok(Box::new(surface))
    })
}

pub fn module_memory_bytes() -> Option<u64> {
    let pages = core::arch::wasm32::memory_size(0);
    Some(u64::try_from(pages).ok()? * 65_536)
}
