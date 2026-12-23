use playdqmj1_engine::diagnostics::{Words, cause};
use playdqmj1_engine::{DisplayMode, QualityPreset, Resolution, SettingChange, SettingKind};

use crate::figures::Hundredths;
use crate::menu::MenuView;
use crate::menu_layout::{MARKER_COLUMNS, MIN_COLUMNS};
use crate::menu_page::{COST_COLUMNS, Page, REFUSED};
use crate::palette::MUTED;

const MENU_NOTE: &str = "Menus keep the screen size";
const CONSOLE_NOTE: &str = "Classic keeps console pixels";
const CONSOLE_LABEL: &str = "Classic";
const DISPLAY_NOTE: &str = "Another Display frees it";
const QUALITY_NOTE: &str = "Another Quality frees it";
const BOTH_NOTE: &str = "Change Display and Quality";
const SCALE_COLUMNS: usize = "200% ".len();
const REFUSED_COLUMNS: usize = MARKER_COLUMNS + SCALE_COLUMNS + "n/a (out of memory)".len();
const _: () = assert!(MENU_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(CONSOLE_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(DISPLAY_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(QUALITY_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(BOTH_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(REFUSED_COLUMNS <= MIN_COLUMNS);

impl Page<'_> {
    fn resolution_title(&mut self) -> usize {
        let label = SettingKind::Resolution.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!("{label:<title$}{:>COST_COLUMNS$}", "GPU ms");
        self.print(self.layout.cost_line(), 0, MUTED, text);
        title
    }

    pub fn console_picture(&mut self, view: MenuView<'_>) {
        let title = self.resolution_title();
        let line = self.layout.cost_line() + 1;
        self.print(line, 0, MUTED, format_args!("* {CONSOLE_LABEL}"));
        match view.resolution.console_gpu_ms {
            Some(ms) => self.time((line, title), COST_COLUMNS, Ok(ms)),
            None => self.not_measured((line, title)),
        }
        let note = self.layout.note_line();
        self.print(note, 0, MUTED, format_args!("{CONSOLE_NOTE}"));
        let is_console = view.settings.display == DisplayMode::ClassicDs;
        let way_out = match (is_console, view.settings.quality) {
            (true, QualityPreset::Classic) => BOTH_NOTE,
            (true, _) => DISPLAY_NOTE,
            (false, _) => QUALITY_NOTE,
        };
        self.print(note + 1, 0, MUTED, format_args!("{way_out}"));
        self.picture(view);
    }

    pub fn resolutions(&mut self, choices: &[SettingChange], view: MenuView<'_>) {
        let title = self.resolution_title();
        let report = view.resolution;
        for (index, change) in choices.iter().copied().enumerate() {
            let SettingChange::Resolution(resolution) = change else {
                continue;
            };
            let line = self.option(index, change, view);
            let scale = match resolution {
                Resolution::Auto => report.scale.ok().filter(|_| report.target_ms.is_ok()),
                Resolution::Fixed(scale) => Some(scale),
            };
            if let Some(cause) = view.gap(change) {
                let column = MARKER_COLUMNS + SCALE_COLUMNS;
                self.print(line, column, REFUSED, format_args!("n/a ({cause})"));
            } else if let Some(ms) = scale.and_then(|scale| report.gpu_ms[scale.index()]) {
                self.time((line, title), COST_COLUMNS, Ok(ms));
            } else {
                self.not_measured((line, title));
            }
        }
        self.aim(view);
        self.print(
            self.layout.note_line() + 1,
            0,
            MUTED,
            format_args!("{MENU_NOTE}"),
        );
        self.picture(view);
    }

    fn aim(&mut self, view: MenuView<'_>) {
        let line = self.layout.note_line();
        match view.resolution.target_ms {
            Ok(ms) => {
                let rate = Hundredths(1_000.0 / ms);
                self.print(line, 0, MUTED, format_args!("Auto aims at {rate} FPS"));
            }
            Err(cause::FIXED_RESOLUTION | cause::CONSOLE_PICTURE) => {}
            Err(cause) => {
                let cause = Words(cause);
                self.print(line, 0, MUTED, format_args!("Auto at 100%: {cause}"));
            }
        }
    }
}
