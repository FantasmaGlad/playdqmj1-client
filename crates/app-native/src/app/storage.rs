use playdqmj1_engine::Session;
use playdqmj1_engine::session::MAX_PREFERENCES_BYTES;

use super::NativeApp;
use crate::config_dir::ConfigDir;
use crate::preferences::Preferences;
use crate::saver::{QUIET, Saver};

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
        let Some(dir) = ConfigDir::locate() else {
            session
                .log
                .push("settings not kept: no configuration folder");
            return Self::unsaved(Preferences::default(), session);
        };
        let text = dir
            .read(SETTINGS_FILE, MAX_PREFERENCES_BYTES)
            .unwrap_or_else(|err| {
                let path = dir.file(SETTINGS_FILE);
                let line = format!("saved settings ignored: {err} ({})", path.display());
                session.log.push(line);
                None
            });
        let preferences = Preferences::restore(&text.unwrap_or_default(), session);
        let mut storage = Self::unsaved(preferences, session);
        storage.dir = Some(dir.clone());
        match Saver::start(dir, SETTINGS_FILE, QUIET) {
            Ok(saver) => storage.saver = Some(saver),
            Err(err) => session.log.push(format!("settings not kept: {err}")),
        }
        storage
    }

    fn unsaved(preferences: Preferences, session: &Session) -> Self {
        Self {
            saved: preferences.to_text(session),
            preferences,
            dir: None,
            saver: None,
        }
    }
}

impl NativeApp {
    pub(super) fn save_changes(&mut self) {
        let Some(saver) = self.storage.saver.as_ref() else {
            return;
        };
        if let Some(failure) = saver.failure() {
            self.frontend.session.log.push(failure);
        }
        let text = self.storage.preferences.to_text(&self.frontend.session);
        if text != self.storage.saved {
            saver.save(text.clone());
            self.storage.saved = text;
        }
    }
}
