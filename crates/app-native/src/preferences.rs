use core::fmt::Write;
use core::ops::RangeInclusive;
use std::path::{Path, PathBuf, absolute};

use playdqmj1_engine::Session;
use playdqmj1_engine::session::{MAX_PREFERENCES_BYTES, preference_pairs};

pub const MIN_WINDOW: (u32, u32) = (320, 240);
const WINDOW_SIDES: RangeInclusive<u32> = 240..=16_384;

const FULLSCREEN: &str = "fullscreen";
const MAXIMIZED: &str = "maximized";
const WINDOW_SIZE: &str = "window_size";
const WINDOW_POSITION: &str = "window_position";
const LAST_ROM: &str = "last_rom";
const LONGEST_SETTINGS: usize = 1_024;
const LONGEST_ROM: usize = MAX_PREFERENCES_BYTES - LONGEST_SETTINGS;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preferences {
    pub fullscreen: bool,
    pub maximized: bool,
    pub size: Option<(u32, u32)>,
    pub position: Option<(i32, i32)>,
    rom: Option<PathBuf>,
}

fn switch(value: &str) -> Option<bool> {
    match value {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

const fn switch_id(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

fn window_size(value: &str) -> Option<(u32, u32)> {
    let (width, height) = value.split_once('x')?;
    let size = (width.parse().ok()?, height.parse().ok()?);
    let fits = size.0 >= MIN_WINDOW.0 && size.1 >= MIN_WINDOW.1;
    (fits && WINDOW_SIDES.contains(&size.0) && WINDOW_SIDES.contains(&size.1)).then_some(size)
}

fn window_position(value: &str) -> Option<(i32, i32)> {
    let (x, y) = value.split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

impl Preferences {
    pub fn restore(text: &str, session: &mut Session) -> Self {
        let mut restored = Self::default();
        for (id, value) in preference_pairs(text) {
            if restored.set(id, value).is_none() {
                session.restore_preference(id, value);
            }
        }
        restored
    }

    fn set(&mut self, id: &str, value: &str) -> Option<()> {
        match id {
            FULLSCREEN => self.fullscreen = switch(value)?,
            MAXIMIZED => self.maximized = switch(value)?,
            WINDOW_SIZE => self.size = Some(window_size(value)?),
            WINDOW_POSITION => self.position = Some(window_position(value)?),
            LAST_ROM => {
                let path = PathBuf::from(value);
                self.rom = Some(path.is_absolute().then_some(path)?);
            }
            _ => return None,
        }
        Some(())
    }

    pub fn rom(&self) -> Option<&Path> {
        self.rom.as_deref()
    }

    pub fn remember_rom(&mut self, path: &Path) -> bool {
        self.rom = absolute(path).ok().filter(|path| {
            path.to_str()
                .is_some_and(|text| text.len() <= LONGEST_ROM && !text.contains(char::is_control))
        });
        self.rom.is_some()
    }

    pub fn to_text(&self, session: &Session) -> String {
        let mut text = session.preferences();
        let _ = writeln!(text, "{FULLSCREEN}={}", switch_id(self.fullscreen));
        let _ = writeln!(text, "{MAXIMIZED}={}", switch_id(self.maximized));
        if let Some((width, height)) = self.size {
            let _ = writeln!(text, "{WINDOW_SIZE}={width}x{height}");
        }
        if let Some((x, y)) = self.position {
            let _ = writeln!(text, "{WINDOW_POSITION}={x},{y}");
        }
        if let Some(rom) = self.rom.as_deref().and_then(Path::to_str) {
            let _ = writeln!(text, "{LAST_ROM}={rom}");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use playdqmj1_engine::Settings;

    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_settings_the_window_and_the_rom_come_back() {
        use playdqmj1_engine::{MasterVolume, SettingChange};

        let mut session = Session::new(0);
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        let mut saved = Preferences {
            fullscreen: true,
            maximized: true,
            size: Some((800, 600)),
            position: Some((-8, 40)),
            rom: None,
        };
        assert!(saved.remember_rom(Path::new("/roms/a=b \u{e9}.nds")));
        let text = saved.to_text(&session);
        assert!(
            text.ends_with(
                "fullscreen=on\nmaximized=on\nwindow_size=800x600\nwindow_position=-8,40\nlast_rom=/roms/a=b \u{e9}.nds\n"
            ),
            "{text}"
        );
        let mut next = Session::new(0);
        assert_eq!(Preferences::restore(&text, &mut next), saved);
        assert_eq!(next.settings(), session.settings());
        assert!(next.log.is_empty());
    }

    #[test]
    fn a_value_out_of_bounds_is_ignored_and_logged() {
        let refused = [
            "fullscreen=yes",
            "window_size=319x240",
            "window_size=320x239",
            "window_size=20000x600",
            "window_size=-800x600",
            "window_position=9999999999,0",
            "window_position=1",
            "zoom=2",
            "last_rom=a.nds",
        ];
        let mut session = Session::new(0);
        let restored = Preferences::restore(&refused.join("\n"), &mut session);
        assert_eq!(restored, Preferences::default());
        assert_eq!(*session.settings(), Settings::default());
        for (line, value) in session.log.lines().zip(refused) {
            assert_eq!(line, format!("saved setting ignored: {value}"));
        }
        assert_eq!(session.log.len(), refused.len());
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_does_not_fit_the_file_is_not_kept() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let session = Session::new(0);
        let mut preferences = Preferences::default();
        for path in [&b"/roms/\xff.nds"[..], b"/roms/a\nb.nds"] {
            assert!(!preferences.remember_rom(Path::new(OsStr::from_bytes(path))));
            assert_eq!(preferences, Preferences::default());
        }
        let long = |bytes: usize| PathBuf::from(format!("/{}", "a".repeat(bytes - 1)));
        assert!(!preferences.remember_rom(&long(LONGEST_ROM + 1)));
        assert_eq!(preferences, Preferences::default());
        let mut widest = Preferences {
            size: Some((16_384, 16_384)),
            position: Some((i32::MIN, i32::MIN)),
            ..Preferences::default()
        };
        let without = widest.to_text(&session).len() + LAST_ROM.len() + "=\n".len();
        assert!(without * 2 < LONGEST_SETTINGS, "{without}");
        assert!(widest.remember_rom(&long(LONGEST_ROM)));
        let text = widest.to_text(&session);
        assert!(text.len() <= MAX_PREFERENCES_BYTES);
        let mut next = Session::new(0);
        assert_eq!(Preferences::restore(&text, &mut next), widest);
    }
}
