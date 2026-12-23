use std::path::{Path, PathBuf};
use std::thread;

use playdqmj1_ui::Frontend;
use rfd::AsyncFileDialog;

use super::{AppEvent, NativeApp};
use crate::preferences::Preferences;
use crate::rom_file::{RomEvent, RomFile, RomReader, Ticket};

const PATH_NOT_KEPT: &str =
    "this ROM will not reopen by itself: its path is too long or not plain text";
const NOTHING_CHOSEN: &str = "no file chosen";
const NOTHING_CHOSEN_OR_DROPPED: &str =
    "no file chosen; a .nds file can also be dropped on the window";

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
        if let Some(path) = path {
            self.open_rom(path);
            return;
        }
        let line = nothing_chosen(self.frontend.takes_drops);
        self.frontend.session.log.push(line);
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

const fn nothing_chosen(takes_drops: bool) -> &'static str {
    if takes_drops {
        NOTHING_CHOSEN_OR_DROPPED
    } else {
        NOTHING_CHOSEN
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
        match event {
            RomEvent::Digest(digest) => {
                if self.reader.is_mounted(ticket) {
                    self.frontend.session.set_rom_digest(&digest);
                }
            }
            _ if !self.reader.is_latest(ticket) => {}
            RomEvent::Progress { done, total } => self.frontend.rom_reading(done, total),
            RomEvent::Failed(reason) => self.frontend.refuse_rom(reason),
            RomEvent::Read(rom) => self.mount(ticket, rom),
        }
    }

    fn mount(&mut self, ticket: Ticket, rom: RomFile) {
        let session = &mut self.frontend.session;
        if session.load_rom(Box::new(rom.bytes)).is_err() {
            return;
        }
        self.reader.mount(ticket);
        if !self.preferences.remember_rom(&rom.path) {
            session.log.push(PATH_NOT_KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::{fs, io};

    use playdqmj1_core::nds::digest::sha256;
    use playdqmj1_engine::diagnostics::sha256_prefix;
    use playdqmj1_engine::{PlatformReport, RomStage, Session};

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
        let mut tickets = Vec::new();
        for (ticket, event) in last {
            tickets.push(ticket);
            desk.receive(ticket, event);
        }
        let stage = desk.frontend.session.rom_stage();
        assert!(matches!(stage, RomStage::Refused(_)), "{stage:?}");
        assert_eq!(desk.preferences.rom(), None);
        assert!(tickets.iter().all(|ticket| !reader.is_mounted(*ticket)));
        Ok(())
    }

    fn cartridge() -> Vec<u8> {
        let mut rom = vec![0; 0x209];
        for (offset, bytes) in [
            (0x00C, &b"AJRP"[..]),
            (0x040, &[0x00, 0x02, 0x00, 0x00, 0x09]),
            (0x15C, &[0x55, 0xE1, 0xD8, 0xDC]),
            (0x200, &[0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]),
        ] {
            rom[offset..offset + bytes.len()].copy_from_slice(bytes);
        }
        rom
    }

    #[test]
    fn a_digest_never_names_another_rom_than_the_mounted_one() -> io::Result<()> {
        let scratch = Scratch::new("rom-digest")?;
        let (good, bad) = (
            scratch.path().join("good.nds"),
            scratch.path().join("bad.nds"),
        );
        fs::write(&good, cartridge())?;
        fs::write(&bad, "not a ROM")?;
        let reader = RomReader::default();
        let mut frontend = Frontend::new(Session::new(0));
        let mut digests = Vec::new();
        for path in [&good, &bad] {
            for (ticket, event) in read(&reader, path)? {
                let mut desk = RomDesk {
                    reader: &reader,
                    frontend: &mut frontend,
                    preferences: &mut Preferences::default(),
                };
                desk.receive(ticket, event);
            }
            let report = PlatformReport::new("native", "test");
            let rom = frontend.session.snapshot(report).rom;
            digests.push(rom.map(|rom| rom.sha256_prefix));
        }
        let expected = sha256_prefix(&sha256(&cartridge()));
        assert_eq!(digests, [Ok(Ok(expected.clone())), Ok(Ok(expected))]);
        Ok(())
    }

    #[test]
    fn a_refused_file_leaves_the_digest_of_the_mounted_rom() -> io::Result<()> {
        let scratch = Scratch::new("rom-digest-late")?;
        let (good, bad) = (
            scratch.path().join("good.nds"),
            scratch.path().join("bad.nds"),
        );
        fs::write(&good, cartridge())?;
        fs::write(&bad, "not a ROM")?;
        let reader = RomReader::default();
        let mut frontend = Frontend::new(Session::new(0));
        let mut receive = |events: Vec<(Ticket, RomEvent)>| {
            for (ticket, event) in events {
                let mut desk = RomDesk {
                    reader: &reader,
                    frontend: &mut frontend,
                    preferences: &mut Preferences::default(),
                };
                desk.receive(ticket, event);
            }
        };
        let is_digest = |(_, event): &(Ticket, RomEvent)| matches!(event, RomEvent::Digest(_));
        let (late, first) = read(&reader, &good)?.into_iter().partition(is_digest);
        receive(first);
        receive(read(&reader, &bad)?);
        receive(late);
        let report = PlatformReport::new("native", "test");
        let rom = frontend.session.snapshot(report).rom;
        let expected = sha256_prefix(&sha256(&cartridge()));
        assert_eq!(rom.map(|rom| rom.sha256_prefix), Ok(Ok(expected)));
        Ok(())
    }
}
