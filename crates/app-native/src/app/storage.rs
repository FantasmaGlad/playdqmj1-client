use std::io;

use playdqmj1_engine::Session;
use playdqmj1_engine::session::MAX_PREFERENCES_BYTES;

use crate::config_dir::ConfigDir;
use crate::preferences::Preferences;
use crate::saver::{PACE, Saver, unlocked};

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
            Err(err) if err.kind() == io::ErrorKind::InvalidData => recovered(&dir, session),
            read => (text_of(&dir, read, session), true),
        };
        let preferences = Preferences::restore(&text, session);
        let mut storage = Self::unsaved(preferences, Some(dir.clone()), session);
        if writable {
            match Saver::start(dir, SETTINGS_FILE, storage.saved.clone(), PACE) {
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

    pub(super) fn finish(mut self, before: Option<String>) -> Option<String> {
        let unsaved = self.saver.as_mut().and_then(Saver::close);
        let failures = before.into_iter().chain(unsaved);
        failures.reduce(|one, other| format!("{one}\n{other}"))
    }

    pub(super) fn save_changes(&mut self, session: &mut Session) -> bool {
        let Some(saver) = self.saver.as_ref() else {
            return false;
        };
        if let Some(failure) = saver.failure() {
            session.log.push(failure);
        }
        let text = self.preferences.to_text(session);
        let is_changed = text != self.saved;
        if is_changed {
            saver.save(text.clone());
            self.saved = text;
        }
        is_changed
    }
}

fn text_of(dir: &ConfigDir, read: io::Result<Option<String>>, session: &mut Session) -> String {
    let text = read.unwrap_or_else(|err| {
        let path = dir.file(SETTINGS_FILE);
        let line = format!("saved settings ignored: {err} ({})", path.display());
        session.log.push(line);
        None
    });
    text.unwrap_or_default()
}

fn recovered(dir: &ConfigDir, session: &mut Session) -> (String, bool) {
    let lock = match dir.lock(SETTINGS_FILE, PACE.lock) {
        Ok(lock) => lock,
        Err(err) => {
            session.log.push(format!("settings not kept: {err}"));
            return (String::new(), false);
        }
    };
    if let Some(err) = lock.missing.as_ref() {
        session.log.push(unlocked(SETTINGS_FILE, err));
    }
    let read = dir.read(SETTINGS_FILE, MAX_PREFERENCES_BYTES);
    let is_refused = |err: &io::Error| err.kind() == io::ErrorKind::InvalidData;
    let refused = read.as_ref().is_err_and(is_refused);
    let text = text_of(dir, read, session);
    (text, !refused || set_aside(dir, session))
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

    use playdqmj1_engine::{MasterVolume, QualityPreset, SettingChange};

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

    #[test]
    fn the_second_of_two_apps_that_refuse_a_file_keeps_its_own_settings() -> io::Result<()> {
        let scratch = Scratch::new("storage-both")?;
        let dir = ConfigDir::at(scratch.path());
        fs::write(dir.file(SETTINGS_FILE), REFUSED)?;
        let first = mute_and_close(&dir);
        let mut second = Session::new(1);
        let (text, writable) = recovered(&dir, &mut second);
        assert!(writable && second.log.is_empty(), "{:?}", second.log);
        Preferences::restore(&text, &mut second);
        assert_eq!(second.settings(), first.settings());
        assert!(!dir.file("settings.conf.refused.2").exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_now_stays_in_place_and_keeps_its_settings() -> io::Result<()> {
        let scratch = Scratch::new("storage-unread")?;
        let dir = ConfigDir::at(scratch.path());
        let file = dir.file(SETTINGS_FILE);
        std::os::unix::fs::symlink(&file, &file)?;
        let mut session = Session::new(0);
        let mut storage = Storage::open_in(dir.clone(), &mut session);
        let line = session.log.lines().next().unwrap_or_default();
        assert!(line.starts_with("saved settings ignored: "), "{line}");
        assert_eq!(session.log.len(), 1);
        fs::remove_file(&file)?;
        fs::write(&file, "quality_preset=high\n")?;
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        storage.save_changes(&mut session);
        assert_eq!(storage.finish(None), None);
        let kept = *reopened(&dir).settings();
        assert_eq!(kept.quality, QualityPreset::High);
        assert_eq!(kept.volume, MasterVolume::MUTE);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn settings_whose_folder_comes_back_later_are_still_kept() -> io::Result<()> {
        let scratch = Scratch::new("storage-away")?;
        let folder = scratch.path().join("folder");
        fs::write(&folder, "")?;
        let dir = ConfigDir::at(&folder);
        let mut session = Session::new(0);
        let mut storage = Storage::open_in(dir.clone(), &mut session);
        let line = session.log.lines().next().unwrap_or_default();
        assert!(line.starts_with("saved settings ignored: "), "{line}");
        fs::remove_file(&folder)?;
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        storage.save_changes(&mut session);
        assert_eq!(storage.finish(None), None);
        assert_eq!(reopened(&dir).settings(), session.settings());
        Ok(())
    }

    #[test]
    fn a_change_is_sent_once_and_nothing_is_sent_without_one() -> io::Result<()> {
        let scratch = Scratch::new("storage-once")?;
        let mut session = Session::new(0);
        let dir = ConfigDir::at(scratch.path());
        let mut storage = Storage::open_in(dir.clone(), &mut session);
        assert!(!storage.save_changes(&mut session));
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        assert!(storage.save_changes(&mut session));
        assert!(!storage.save_changes(&mut session));
        assert_eq!(storage.finish(None), None);
        Ok(())
    }

    #[test]
    fn the_last_failure_is_handed_over_when_the_app_closes() -> io::Result<()> {
        let scratch = Scratch::new("storage-last")?;
        let folder = scratch.path().join("folder");
        let mut session = Session::new(0);
        let mut storage = Storage::open_in(ConfigDir::at(&folder), &mut session);
        fs::write(&folder, "")?;
        session.apply(SettingChange::Volume(MasterVolume::MUTE));
        storage.save_changes(&mut session);
        let failure = storage.finish(Some(String::from("no window")));
        let failure = failure.unwrap_or_default();
        assert!(failure.starts_with("no window\n"), "{failure}");
        assert!(failure.contains("settings.conf not saved: "), "{failure}");
        Ok(())
    }

    #[test]
    fn two_apps_keep_the_settings_of_each_other() -> io::Result<()> {
        let scratch = Scratch::new("storage-two")?;
        let dir = ConfigDir::at(scratch.path());
        let mut sessions = [Session::new(0), Session::new(1)];
        let [one, two] = &mut sessions;
        let mut storages = [
            Storage::open_in(dir.clone(), one),
            Storage::open_in(dir.clone(), two),
        ];
        one.apply(SettingChange::Volume(MasterVolume::MUTE));
        two.apply(SettingChange::Quality(QualityPreset::Classic));
        for (storage, session) in storages.iter_mut().zip(&mut sessions) {
            storage.save_changes(session);
        }
        drop(storages);
        let kept = *reopened(&dir).settings();
        assert_eq!(kept.quality, QualityPreset::Classic);
        assert_eq!(kept.volume, MasterVolume::MUTE);
        Ok(())
    }
}
