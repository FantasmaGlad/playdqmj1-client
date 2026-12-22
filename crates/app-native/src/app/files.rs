use std::path::{Path, PathBuf};
use std::thread;

use playdqmj1_ui::Frontend;
use rfd::AsyncFileDialog;

use super::{AppEvent, NativeApp};
use crate::preferences::Preferences;
use crate::rom_file::{RomEvent, RomFile, RomReader, Ticket};

const PATH_NOT_KEPT: &str = "this ROM will not reopen by itself: its path is not plain text";
const NOTHING_CHOSEN: &str = "no file chosen; a .nds file can also be dropped on the window";

impl NativeApp {
    pub(super) fn choose_rom(&mut self) {
        if self.choosing {
            return;
        }
        let mut dialog = AsyncFileDialog::new()
            .set_title("Open a ROM")
            .add_filter("Nintendo DS ROM", &["nds", "NDS"]);
        if cfg!(not(target_os = "macos")) {
            dialog = dialog.add_filter("All files", &["*"]);
        }
        if let Some(folder) = self.storage.preferences.rom().and_then(Path::parent) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(windows) = self.windows.as_ref() {
            dialog = dialog.set_parent(&windows.main);
        }
        let choice = dialog.pick_file();
        let events = self.events.clone();
        let wait = move || {
            let path = pollster::block_on(choice).map(|file| file.path().to_owned());
            drop(events.send_event(AppEvent::Chosen(path)));
        };
        match thread::Builder::new()
            .name(String::from("file dialog"))
            .spawn(wait)
        {
            Ok(_) => self.choosing = true,
            Err(err) => {
                let log = &mut self.frontend.session.log;
                log.push(format!("file dialog not started: {err}"));
            }
        }
    }

    pub(super) fn receive_choice(&mut self, path: Option<PathBuf>) {
        self.choosing = false;
        match path {
            Some(path) => self.open_rom(path),
            None => self.frontend.session.log.push(NOTHING_CHOSEN),
        }
    }

    pub(super) fn open_rom(&mut self, path: PathBuf) {
        let events = self.events.clone();
        let started = self.reader.read(path, move |ticket, event| {
            drop(events.send_event(AppEvent::Rom(ticket, event)));
        });
        if let Err(err) = started {
            self.frontend
                .refuse_rom(format!("ROM reader not started: {err}"));
        }
    }

    pub(super) fn receive_rom(&mut self, ticket: Ticket, event: RomEvent) {
        let mut desk = RomDesk {
            reader: &self.reader,
            frontend: &mut self.frontend,
            preferences: &mut self.storage.preferences,
        };
        desk.receive(ticket, event);
    }
}

#[derive(Debug)]
struct RomDesk<'a> {
    reader: &'a RomReader,
    frontend: &'a mut Frontend,
    preferences: &'a mut Preferences,
}

impl RomDesk<'_> {
    fn receive(&mut self, ticket: Ticket, event: RomEvent) {
        if !self.reader.is_latest(ticket) {
            return;
        }
        match event {
            RomEvent::Progress { done, total } => self.frontend.rom_reading(done, total),
            RomEvent::Failed(reason) => self.frontend.refuse_rom(reason),
            RomEvent::Read(rom) => self.mount(rom),
        }
    }

    fn mount(&mut self, rom: RomFile) {
        let session = &mut self.frontend.session;
        if session.load_rom(Box::new(rom.bytes)).is_err() {
            return;
        }
        session.set_rom_digest(&rom.sha256);
        if !self.preferences.remember_rom(&rom.path) {
            session.log.push(PATH_NOT_KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::{fs, io};

    use playdqmj1_engine::{RomStage, Session};

    use super::*;
    use crate::scratch::Scratch;

    fn read(reader: &RomReader, path: &Path) -> io::Result<Vec<(Ticket, RomEvent)>> {
        let (events, inbox) = mpsc::channel();
        reader.read(path.to_owned(), move |ticket, event| {
            drop(events.send((ticket, event)));
        })?;
        Ok(inbox.iter().collect())
    }

    #[test]
    fn neither_a_late_file_nor_a_refused_one_is_kept() -> io::Result<()> {
        let scratch = Scratch::new("rom-desk")?;
        let path = scratch.path().join("game.nds");
        fs::write(&path, "not a ROM")?;
        let reader = RomReader::default();
        let late = read(&reader, &path)?;
        let last = read(&reader, &path)?;
        let mut desk = RomDesk {
            reader: &reader,
            frontend: &mut Frontend::new(Session::new(0)),
            preferences: &mut Preferences::default(),
        };
        for (ticket, event) in late {
            desk.receive(ticket, event);
        }
        assert_eq!(desk.frontend.session.rom_stage(), RomStage::Empty);
        for (ticket, event) in last {
            desk.receive(ticket, event);
        }
        let stage = desk.frontend.session.rom_stage();
        assert!(matches!(stage, RomStage::Refused(_)), "{stage:?}");
        assert_eq!(desk.preferences.rom(), None);
        Ok(())
    }
}
