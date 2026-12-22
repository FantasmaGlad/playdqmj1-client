use std::sync::Arc;

use playdqmj1_audio::AudioCommand;
use playdqmj1_core::nds::NdsError;
use playdqmj1_core::nds::region::Region;

use super::music::SoundArchive;
use super::{Session, SessionError};
use crate::diagnostics::{JsonObject, RomStats, cause, sha256_prefix, sha256_prefix_from_hex};
use crate::model_catalog::{CatalogScan, ModelCatalog};
use crate::rom_store::{RomSource, RomStore, check_rom_size};

const NO_SEQUENCE: &str = "no sequence to play in the sound archive of this ROM";

#[derive(Debug, Default)]
pub(super) struct RomState {
    pub(super) store: Option<RomStore>,
    pub(super) catalog: ModelCatalog,
    pub(super) scan: Option<CatalogScan>,
    pub(super) region: Option<&'static str>,
    pub(super) sequences: Vec<(usize, String)>,
    pub(super) sounds: Option<Arc<SoundArchive>>,
    generation: u32,
    title: String,
    sha256_prefix: Option<String>,
    reading: Option<RomProgress>,
    refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomSummary {
    pub region: &'static str,
    pub game_code: String,
    pub files: usize,
    pub sequences: usize,
}

impl RomSummary {
    pub fn to_json(&self) -> String {
        JsonObject::new()
            .string("region", self.region)
            .string("game_code", &self.game_code)
            .number("files", self.files)
            .number("sequences", self.sequences)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RomProgress {
    pub done: u64,
    pub total: u64,
}

impl RomProgress {
    pub fn percent(self) -> u8 {
        let done = u128::from(self.done.min(self.total)) * 100;
        u8::try_from(done / u128::from(self.total.max(1))).unwrap_or(100)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomStage<'a> {
    Empty,
    Reading(RomProgress),
    Indexing(RomProgress),
    Refused(&'a str),
    Ready,
}

pub(super) const fn fault(err: &NdsError) -> &'static str {
    match err {
        NdsError::UnsupportedRegion(_) => "this is another game",
        NdsError::Truncated { .. }
        | NdsError::InvalidLogoCrc { .. }
        | NdsError::InvalidHeaderCrc { .. } => "this is not a Nintendo DS ROM",
        _ => "this ROM is damaged",
    }
}

impl Session {
    pub fn load_rom(&mut self, source: Box<dyn RomSource>) -> Result<RomSummary, SessionError> {
        match open_store(source) {
            Ok(store) => Ok(self.mount(store)),
            Err(err) => {
                self.refuse_rom(err.to_string());
                Err(err)
            }
        }
    }

    fn mount(&mut self, store: RomStore) -> RomSummary {
        let region = region_id(store.index().profile().region);
        let game_code = store.index().header().game_code_str().to_owned();
        let files = store.entries().len();
        let sounds = SoundArchive::open(&store)
            .map_err(|err| self.log.push(format!("sound archive rejected: {err}")))
            .ok()
            .map(Arc::new);
        let sequences = sounds.as_ref().map(|sounds| sounds.playable_sequences());
        if sequences.as_ref().is_some_and(Vec::is_empty) {
            self.log.push(NO_SEQUENCE);
        }
        self.rom = RomState {
            region: Some(region),
            title: format!("{region} {game_code}"),
            generation: self.rom.generation.wrapping_add(1),
            scan: Some(CatalogScan::default()),
            sequences: sequences.unwrap_or_default(),
            sounds,
            store: Some(store),
            ..RomState::default()
        };
        self.audio_outbox.push(AudioCommand::StopAll);
        self.music.forget();
        self.select_sequence(0);
        self.model = None;
        self.model_summary = None;
        self.model_index = None;
        RomSummary {
            region,
            game_code,
            files,
            sequences: self.rom.sequences.len(),
        }
    }

    pub fn rom_reading(&mut self, done: u64, total: u64) {
        self.rom.refusal = None;
        self.rom.reading = Some(RomProgress { done, total });
    }

    pub fn refuse_rom(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        self.log.push(reason.clone());
        self.rom.reading = None;
        self.rom.refusal = Some(reason);
    }

    pub fn dismiss_refusal(&mut self) -> bool {
        self.rom.store.is_some() && self.rom.refusal.take().is_some()
    }

    pub fn rom_stage(&self) -> RomStage<'_> {
        let rom = &self.rom;
        if let Some(progress) = rom.reading {
            return RomStage::Reading(progress);
        }
        if let Some(reason) = rom.refusal.as_deref() {
            return RomStage::Refused(reason);
        }
        let Some(store) = rom.store.as_ref() else {
            return RomStage::Empty;
        };
        rom.scan.as_ref().map_or(RomStage::Ready, |scan| {
            RomStage::Indexing(RomProgress {
                done: scan.scanned() as u64,
                total: store.entries().len() as u64,
            })
        })
    }

    pub fn rom_title(&self) -> Option<&str> {
        self.rom.store.as_ref().map(|_| self.rom.title.as_str())
    }

    pub const fn is_rom_ready(&self) -> bool {
        self.rom.store.is_some() && self.rom.scan.is_none()
    }

    pub const fn is_loading(&self) -> bool {
        self.rom.scan.is_some()
    }

    pub const fn rom_generation(&self) -> u32 {
        self.rom.generation
    }

    pub fn set_rom_sha256_hex(&mut self, generation: u32, hex: &str) -> bool {
        if generation != self.rom.generation {
            return false;
        }
        let Some(prefix) = sha256_prefix_from_hex(hex) else {
            return false;
        };
        self.rom.sha256_prefix = Some(prefix);
        true
    }

    pub fn set_rom_digest(&mut self, digest: &[u8; 32]) {
        self.rom.sha256_prefix = Some(sha256_prefix(digest));
    }

    pub(super) fn rom_stats(&self) -> Option<RomStats> {
        let files = self.rom.store.as_ref()?.entries().len();
        let indexed = self.rom.scan.as_ref().map_or(files, CatalogScan::scanned);
        Some(RomStats {
            sha256_prefix: self.rom.sha256_prefix.clone().ok_or(cause::PENDING),
            files: u32::try_from(files).unwrap_or(u32::MAX),
            indexed_files: u32::try_from(indexed).unwrap_or(u32::MAX),
            rejected_blobs: if self.is_loading() {
                Err(cause::PENDING)
            } else {
                Ok(self.rom.catalog.rejected_blobs)
            },
        })
    }
}

fn open_store(source: Box<dyn RomSource>) -> Result<RomStore, SessionError> {
    check_rom_size(source.len() as u64).map_err(SessionError::Size)?;
    RomStore::open(source).map_err(SessionError::Rom)
}

const fn region_id(region: Region) -> &'static str {
    match region {
        Region::Eur => "eur",
        Region::Usa => "usa",
        Region::Jpn => "jpn",
    }
}

#[cfg(test)]
mod tests {
    use playdqmj1_core::nds::crc16::nds_crc16;

    use super::*;
    use crate::rom_store::{MAX_ROM_BYTES, RomSizeError};

    const LOGO_CRC: usize = 0x15C;
    const HEADER_CRC: usize = 0x15E;

    fn cartridge(game_code: [u8; 4]) -> Vec<u8> {
        let mut rom = vec![0; 0x209];
        rom[0x0C..0x10].copy_from_slice(&game_code);
        rom[0x40..0x44].copy_from_slice(&0x200u32.to_le_bytes());
        rom[0x44..0x48].copy_from_slice(&9u32.to_le_bytes());
        rom[0x200] = 8;
        rom[0x206] = 1;
        let logo = nds_crc16(&rom[0xC0..LOGO_CRC]);
        rom[LOGO_CRC..HEADER_CRC].copy_from_slice(&logo.to_le_bytes());
        let header = nds_crc16(&rom[..HEADER_CRC]);
        rom[HEADER_CRC..0x160].copy_from_slice(&header.to_le_bytes());
        rom
    }

    #[derive(Debug)]
    struct Oversized;

    impl RomSource for Oversized {
        fn len(&self) -> usize {
            usize::try_from(MAX_ROM_BYTES + 1).unwrap_or(usize::MAX)
        }

        fn read(&self, _: core::ops::Range<usize>) -> Option<std::borrow::Cow<'_, [u8]>> {
            None
        }
    }

    #[test]
    fn a_rom_is_read_then_indexed_then_ready() -> Result<(), SessionError> {
        let mut session = Session::new(0);
        assert_eq!(session.rom_stage(), RomStage::Empty);
        assert_eq!(session.rom_title(), None);
        session.rom_reading(1, 4);
        let progress = RomProgress { done: 1, total: 4 };
        assert_eq!(session.rom_stage(), RomStage::Reading(progress));
        assert_eq!(progress.percent(), 25);
        assert_eq!(RomProgress { done: 9, total: 0 }.percent(), 0);
        let summary = session.load_rom(Box::new(cartridge(*b"AJRP")))?;
        assert_eq!((summary.region, summary.files), ("eur", 0));
        assert_eq!(session.rom_title(), Some("eur AJRP"));
        assert!(matches!(session.rom_stage(), RomStage::Indexing(_)));
        assert!(session.finish_loading());
        assert_eq!(session.rom_stage(), RomStage::Ready);
        Ok(())
    }

    #[test]
    fn a_rom_without_a_readable_sound_archive_says_so_once() -> Result<(), SessionError> {
        let mut session = Session::new(0);
        let summary = session.load_rom(Box::new(cartridge(*b"AJRP")))?;
        assert_eq!(summary.sequences, 0);
        session.finish_loading();
        assert!(!session.select_sequence(0));
        let lines: Vec<&str> = session.log.lines().collect();
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].starts_with("sound archive rejected: "),
            "{lines:?}"
        );
        assert!(lines[0].contains("truncated"), "{lines:?}");
        Ok(())
    }

    #[test]
    fn another_rom_stops_the_sound_even_without_a_sequence_of_its_own() -> Result<(), SessionError>
    {
        let mut session = Session::new(0);
        session.load_rom(Box::new(cartridge(*b"AJRP")))?;
        session.drain_audio_commands();
        assert_eq!(session.load_rom(Box::new(vec![0; 9])).ok(), None);
        assert_eq!(session.drain_audio_commands().len(), 0);
        let summary = session.load_rom(Box::new(cartridge(*b"AJRP")))?;
        assert_eq!(summary.sequences, 0);
        let commands = session.drain_audio_commands();
        assert!(
            matches!(commands[..], [AudioCommand::StopAll]),
            "{commands:?}"
        );
        Ok(())
    }

    #[test]
    fn a_digest_is_absent_until_it_is_computed() -> Result<(), SessionError> {
        let mut session = Session::new(0);
        let digest = |session: &Session| session.rom_stats().map(|rom| rom.sha256_prefix);
        assert_eq!(digest(&session), None);
        for prefix in ["9c6295eb", "00ff00ff"] {
            session.load_rom(Box::new(cartridge(*b"AJRP")))?;
            assert_eq!(digest(&session), Some(Err("pending")));
            let hex = prefix.to_owned() + &"0".repeat(56);
            assert!(!session.set_rom_sha256_hex(session.rom_generation() + 1, &hex));
            assert_eq!(digest(&session), Some(Err("pending")));
            assert!(session.set_rom_sha256_hex(session.rom_generation(), &hex));
            assert_eq!(digest(&session), Some(Ok(prefix.to_owned())));
        }
        Ok(())
    }

    #[test]
    fn a_refused_rom_says_why_and_leaves_the_loaded_one() -> Result<(), SessionError> {
        let mut session = Session::new(0);
        let mut text = cartridge(*b"AJRP");
        text.fill(b'a');
        for (rom, reason) in [
            (cartridge(*b"ABCD"), "this is another game: "),
            (text, "this is not a Nintendo DS ROM: "),
            (vec![0; 9], "this is not a Nintendo DS ROM: "),
            (Vec::new(), "ROM size 0 is outside 1 to 536870912 bytes"),
        ] {
            session.rom_reading(0, 1);
            assert!(session.load_rom(Box::new(rom)).is_err());
            let shown = session.log.lines().next_back().unwrap_or_default();
            assert!(shown.starts_with(reason), "{shown}");
            assert_eq!(session.rom_stage(), RomStage::Refused(shown));
            assert!(!session.dismiss_refusal());
        }
        session.load_rom(Box::new(cartridge(*b"AJRP")))?;
        session.finish_loading();
        let generation = session.rom_generation();
        let oversized = session.load_rom(Box::new(Oversized));
        let expected = RomSizeError(MAX_ROM_BYTES + 1);
        assert!(matches!(oversized, Err(SessionError::Size(size)) if size == expected));
        assert!(matches!(session.rom_stage(), RomStage::Refused(_)));
        assert!(session.dismiss_refusal());
        assert_eq!(session.rom_stage(), RomStage::Ready);
        assert_eq!(session.rom_generation(), generation);
        Ok(())
    }
}
