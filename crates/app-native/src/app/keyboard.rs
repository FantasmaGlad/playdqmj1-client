use playdqmj1_ui::UiEvent;
use winit::event::{ElementState, KeyEvent};

use super::NativeApp;
use crate::keys::{map_key, press_of};
use crate::window::{is_fullscreen_key, toggle_fullscreen};

impl NativeApp {
    pub(super) fn key(&mut self, event: &KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        if pressed && is_fullscreen_key(event.physical_key, self.modifiers) {
            if let Some(windows) = self.windows.as_ref().filter(|_| !event.repeat) {
                self.storage.preferences.fullscreen = toggle_fullscreen(&windows.main);
            }
            return;
        }
        let Some(key) = map_key(event.physical_key) else {
            return;
        };
        if !pressed {
            self.frontend.key_up(key);
            return;
        }
        if self.modifiers.alt_key() {
            return;
        }
        let press = press_of(key, event.repeat, self.modifiers);
        let event = self.frontend.key_down(press);
        self.act(event);
    }

    pub(super) fn act(&mut self, event: Option<UiEvent>) {
        match event {
            Some(UiEvent::OpenRom) => self.choose_rom(),
            Some(UiEvent::CopySnapshot) => {
                let snapshot = self.snapshot_json();
                let dir = self.storage.dir.as_ref();
                let line = self.clipboard.deliver(&snapshot, dir);
                self.frontend.session.log.push(line);
            }
            Some(UiEvent::SettingChanged(_)) | None => {}
        }
    }
}
