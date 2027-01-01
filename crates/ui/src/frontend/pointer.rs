use playdqmj1_engine::KeyPress;
use playdqmj1_engine::contract::PointerTarget;

use super::{Frontend, UiEvent};
use crate::countdown::Countdown;
use crate::menu_layout::least_target;
use crate::menu_pointer::MenuTarget;
use crate::menu_word::WORD_MS;

const REPEAT_MS: f32 = 500.0;

#[derive(Debug, Clone, Copy)]
pub(super) struct Switch {
    at: (i32, i32),
    repeats: Countdown,
}

impl Switch {
    fn at(at: (i32, i32)) -> Self {
        let mut repeats = Countdown::default();
        repeats.start(REPEAT_MS);
        Self { at, repeats }
    }

    pub(super) fn pass(&mut self, elapsed_ms: f32) {
        self.repeats.pass(elapsed_ms);
    }

    const fn is_far(&self, (x, y): (i32, i32), target: i32) -> bool {
        let (across, down) = (x.abs_diff(self.at.0), y.abs_diff(self.at.1));
        let target = target.unsigned_abs();
        across >= target || down >= target
    }
}

impl Frontend {
    pub fn pointer_moved(&mut self, at: Option<(i32, i32)>) {
        let before = self.menu_target();
        if at.is_some() && at != self.menu.pointer {
            self.word.start(WORD_MS);
        }
        self.menu.pointer = at;
        let target = least_target(self.dpi_scale);
        self.switched
            .take_if(|switch| at.is_some_and(|at| switch.is_far(at, target)));
        if self.menu_target() != before {
            self.overlay.invalidate();
        }
    }

    pub fn pointer_target(&self) -> PointerTarget {
        if self.menu.open {
            return PointerTarget::Menu;
        }
        let zone = self.overlay.word();
        let is_on = |at| zone.is_some_and(|zone| zone.contains(at));
        if self.menu.pointer.is_some_and(is_on) {
            PointerTarget::MenuWord
        } else {
            PointerTarget::Game
        }
    }

    pub fn pointer_down(&mut self) -> Option<UiEvent> {
        let target = self.pointer_target();
        if target == PointerTarget::Game {
            return self.ask_rom().filter(|_| !self.is_repeated());
        }
        if self.is_repeated() {
            return None;
        }
        if target == PointerTarget::Menu {
            return self.press_menu();
        }
        self.switch_menu(true);
        None
    }

    fn is_repeated(&self) -> bool {
        self.switched
            .is_some_and(|switch| switch.repeats.is_running())
    }

    fn switch_menu(&mut self, open: bool) {
        self.menu.open = open;
        self.switched = self.menu.pointer.map(Switch::at);
        self.overlay.invalidate();
    }

    fn press_menu(&mut self) -> Option<UiEvent> {
        let target = self.menu_target()?;
        let layout = *self.overlay.menu_layout()?;
        self.overlay.invalidate();
        self.menu.hold(*self.session.settings(), &layout);
        match target {
            MenuTarget::Close => self.switch_menu(false),
            MenuTarget::Scroll { down } => self.menu.scroll(down, &layout),
            MenuTarget::Row(index) => self.menu.select(index),
            MenuTarget::Press(index, key) => {
                self.menu.select(index);
                return self.choose(KeyPress::from(key));
            }
            MenuTarget::Step(key) => {
                return self.choose(KeyPress {
                    shift: true,
                    ..KeyPress::from(key)
                });
            }
            MenuTarget::Choice(change) => {
                let settings = *self.session.settings();
                self.session.apply(change);
                let is_new = *self.session.settings() != settings;
                return is_new.then_some(UiEvent::SettingChanged(change));
            }
        }
        None
    }

    fn menu_target(&self) -> Option<MenuTarget> {
        self.overlay.menu_target(&self.session, &self.menu)
    }
}
