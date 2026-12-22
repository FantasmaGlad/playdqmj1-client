use std::path::PathBuf;

use super::{AppEvent, NativeApp};
use crate::rom_file::{RomEvent, RomFile, Ticket};

impl NativeApp {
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
