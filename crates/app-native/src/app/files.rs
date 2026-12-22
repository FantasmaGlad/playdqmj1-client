use std::path::PathBuf;
use std::thread;

use rfd::AsyncFileDialog;

use super::{AppEvent, NativeApp};
use crate::rom_file::{RomEvent, RomFile, Ticket};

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
            let session = &mut self.frontend.session;
            session.refuse_rom(format!("ROM reader not started: {err}"));
        }
    }

    pub(super) fn receive_rom(&mut self, ticket: Ticket, event: RomEvent) {
        if !self.reader.is_latest(ticket) {
            return;
        }
        let session = &mut self.frontend.session;
        match event {
            RomEvent::Progress { done, total } => session.rom_reading(done, total),
            RomEvent::Failed(reason) => session.refuse_rom(reason),
            RomEvent::Read(rom) => self.mount_rom(rom),
        }
    }

    fn mount_rom(&mut self, rom: RomFile) {
        let session = &mut self.frontend.session;
        if session.load_rom(Box::new(rom.bytes)).is_ok() {
            session.set_rom_digest(&rom.sha256);
        }
    }
}
