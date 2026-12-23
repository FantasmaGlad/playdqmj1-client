use playdqmj1_engine::Session;
use playdqmj1_engine::session::MAX_PREFERENCES_BYTES;

use crate::config_dir::ConfigDir;
use crate::preferences::Preferences;
use crate::saver::{PACE, Saver};

const SETTINGS_FILE: &str = "settings.conf";

#[derive(Debug)]
pub(super) struct Storage {
    pub(super) preferences: Preferences,
    pub(super) dir: Option<ConfigDir>,
    saved: String,
    saver: Option<Saver>,
}

impl Storage {
    pub(super) fn open(session: &mut Session) -> Self {
        if let Some(dir) = ConfigDir::locate() {
            return Self::open_in(dir, session);
        }
        session
            .log
            .push("settings not kept: no configuration folder");
        Self::unsaved(Preferences::default(), None, session)
    }

    fn open_in(dir: ConfigDir, session: &mut Session) -> Self {
        let (text, writable) = match dir.read(SETTINGS_FILE, MAX_PREFERENCES_BYTES) {
            Ok(text) => (text.unwrap_or_default(), true),
            Err(err) => {
                let path = dir.file(SETTINGS_FILE);
                let line = format!("saved settings ignored: {err} ({})", path.display());
                session.log.push(line);
                (String::new(), set_aside(&dir, session))
            }
        };
        let preferences = Preferences::restore(&text, session);
        let mut storage = Self::unsaved(preferences, Some(dir.clone()), session);
        if writable {
            match Saver::start(dir, SETTINGS_FILE, PACE) {
                Ok(saver) => storage.saver = Some(saver),
                Err(err) => session.log.push(format!("settings not kept: {err}")),
            }
        }
        storage
    }

    fn unsaved(preferences: Preferences, dir: Option<ConfigDir>, session: &Session) -> Self {
        Self {
            saved: preferences.to_text(session),
            preferences,
            dir,
            saver: None,
        }
    }

    pub(super) fn save_changes(&mut self, session: &mut Session) {
        let Some(saver) = self.saver.as_ref() else {
            return;
        };
        if let Some(failure) = saver.failure() {
            session.log.push(failure);
        }
        let text = self.preferences.to_text(session);
        if text != self.saved {
            saver.save(text.clone());
            self.saved = text;
        }
    }
}

fn set_aside(dir: &ConfigDir, session: &mut Session) -> bool {
    let kept = dir.set_aside(SETTINGS_FILE);
    session.log.push(match &kept {
        Ok(path) => format!("refused settings kept as {}", path.display()),
        Err(err) => format!("settings not kept: the refused file stays in place, {err}"),
    });
    kept.is_ok()
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use playdqmj1_engine::{MasterVolume, SettingChange};

    use super::*;
    use crate::scratch::Scratch;

    const REFUSED: &[u8] = b"master_volume=0\nlast_rom=/x/\xe9.nds\n";

    fn mute_and_close(dir: &ConfigDir) -> Session {
        let mut session = Session::new(0);
        let mut storage = Storage::open_in(dir.clone(), &mut session);
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        storage.save_changes(&mut session);
        session
    }

    fn reopened(dir: &ConfigDir) -> Session {
        let mut session = Session::new(0);
        drop(Storage::open_in(dir.clone(), &mut session));
        session
    }

    #[test]
    fn a_changed_setting_reaches_the_disk_and_comes_back() -> io::Result<()> {
        let scratch = Scratch::new("storage-round-trip")?;
        let dir = ConfigDir::at(scratch.path());
        let changed = mute_and_close(&dir);
        assert!(changed.log.is_empty());
        assert_ne!(changed.settings(), Session::new(0).settings());
        assert_eq!(reopened(&dir).settings(), changed.settings());
        Ok(())
    }

    #[test]
    fn a_refused_file_is_kept_beside_the_new_one() -> io::Result<()> {
        for refused in [REFUSED.to_vec(), vec![b'#'; MAX_PREFERENCES_BYTES + 1]] {
            let scratch = Scratch::new("storage-refused")?;
            let dir = ConfigDir::at(scratch.path());
            fs::write(dir.file(SETTINGS_FILE), &refused)?;
            let changed = mute_and_close(&dir);
            assert_eq!(fs::read(dir.file("settings.conf.refused"))?, refused);
            assert_eq!(reopened(&dir).settings(), changed.settings());
            let lines: Vec<_> = changed.log.lines().collect();
            assert!(
                lines[0].starts_with("saved settings ignored: "),
                "{lines:?}"
            );
            assert!(
                lines[1].starts_with("refused settings kept as "),
                "{lines:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_refused_file_that_cannot_be_moved_is_never_replaced() -> io::Result<()> {
        let scratch = Scratch::new("storage-stuck")?;
        let dir = ConfigDir::at(scratch.path());
        for _ in 0..20 {
            fs::write(dir.file(SETTINGS_FILE), REFUSED)?;
            if dir.set_aside(SETTINGS_FILE).is_err() {
                break;
            }
        }
        let changed = mute_and_close(&dir);
        assert_eq!(fs::read(dir.file(SETTINGS_FILE))?, REFUSED);
        assert!(
            changed
                .log
                .lines()
                .any(|line| line.starts_with("settings not kept: the refused file stays"))
        );
        Ok(())
    }
}
