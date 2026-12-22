use std::cell::Cell;
use std::rc::Rc;

use playdqmj1_engine::SurfaceSource;
use playdqmj1_gfx::wgpu;
use wasm_bindgen::prelude::*;
use web_sys::{Event, HtmlCanvasElement};

pub const CONTEXT_LOST: &str = "webgl2 context lost";

pub fn canvas_source(canvas: HtmlCanvasElement) -> SurfaceSource {
    SurfaceSource::new(move |instance| {
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|err| err.to_string())?;
        Ok(Box::new(surface))
    })
}

#[derive(Debug)]
pub struct WatchedCanvas {
    canvas: HtmlCanvasElement,
    lost: Rc<Cell<bool>>,
    restored: Rc<Cell<bool>>,
}

impl WatchedCanvas {
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, JsValue> {
        let (lost, restored) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        for (name, state) in [("webglcontextlost", true), ("webglcontextrestored", false)] {
            let (lost, restored) = (Rc::clone(&lost), Rc::clone(&restored));
            let listener = Closure::<dyn FnMut(Event)>::new(move |event: Event| {
                event.prevent_default();
                lost.set(state);
                restored.set(!state);
            });
            let listener = listener.into_js_value();
            canvas.add_event_listener_with_callback(name, listener.unchecked_ref())?;
        }
        Ok(Self {
            canvas,
            lost,
            restored,
        })
    }

    pub fn is_lost(&self) -> bool {
        self.lost.get()
    }

    pub fn source(&self) -> SurfaceSource {
        let lost = Rc::clone(&self.lost);
        let canvas = canvas_source(self.canvas.clone());
        SurfaceSource::new(move |instance| {
            if lost.get() {
                return Err(String::from(CONTEXT_LOST));
            }
            canvas.open(instance).map_err(|err| err.to_string())
        })
        .restored_by(Rc::clone(&self.restored))
    }
}

pub fn module_memory_bytes() -> Option<u64> {
    let pages = core::arch::wasm32::memory_size(0);
    Some(u64::try_from(pages).ok()? * 65_536)
}
