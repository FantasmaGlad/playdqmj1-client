use playdqmj1_engine::{Display, DisplayState};
use playdqmj1_gfx::wgpu;
use wasm_bindgen::prelude::*;

use crate::surfaces::WatchedCanvas;
use crate::{PlayDqmj1Session, js_error};

#[wasm_bindgen]
impl PlayDqmj1Session {
    pub fn has_picture(&self) -> bool {
        self.display_state() == Some(DisplayState::Ready)
    }

    pub fn wants_canvas(&self) -> bool {
        self.display_state() == Some(DisplayState::NeedsSurface)
    }

    pub fn replace_canvas(&mut self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        let display = self
            .display
            .as_mut()
            .ok_or_else(|| js_error("gpu not initialized"))?;
        let canvas = WatchedCanvas::new(canvas)?;
        display.replace_main(canvas.source().on_backends(wgpu::Backends::GL));
        self.canvas = Some(canvas);
        Ok(())
    }
}

impl PlayDqmj1Session {
    fn display_state(&self) -> Option<DisplayState> {
        self.display.as_ref().map(Display::state)
    }
}
