use alloc::vec::Vec;
use core::fmt;

use playdqmj1_core::formats::audio::sbnk::NotePatch;
use playdqmj1_core::formats::audio::wave::PcmWave;

use super::wave::{WAVE_LEN, Wave};
use super::{count, short_count, word};
use crate::driver::{LOUDEST, SEQUENCE_PLAYERS};

const MAGIC: [u8; 4] = *b"SEQ1";
const HEADER_LEN: usize = 32;
const PROGRAM_LEN: usize = 4;
const REGION_LEN: usize = 12;
pub const PSG_KIND: u8 = 2;
pub const NOISE_KIND: u8 = 3;
pub const NO_WAVE: u16 = 0xFFFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub low_key: u8,
    pub high_key: u8,
    pub patch: NotePatch,
}

impl Region {
    pub const fn is_wave(&self) -> bool {
        !matches!(self.patch.kind, PSG_KIND | NOISE_KIND)
    }

    fn encode(&self) -> [u8; REGION_LEN] {
        let patch = &self.patch;
        let [wave_low, wave_high] = patch.wave.to_le_bytes();
        [
            self.low_key,
            self.high_key,
            patch.kind,
            patch.base_key,
            patch.attack,
            patch.decay,
            patch.sustain,
            patch.release,
            patch.pan,
            0,
            wave_low,
            wave_high,
        ]
    }

    const fn decode(bytes: &[u8; REGION_LEN]) -> Self {
        Self {
            low_key: bytes[0],
            high_key: bytes[1],
            patch: NotePatch {
                kind: bytes[2],
                wave: u16::from_le_bytes([bytes[10], bytes[11]]),
                wave_archive: 0,
                base_key: bytes[3],
                attack: bytes[4],
                decay: bytes[5],
                sustain: bytes[6],
                release: bytes[7],
                pan: bytes[8],
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub sequence_id: u16,
    pub bank_id: u16,
    pub rejected_waves: u32,
    pub rejected_instruments: u32,
    pub volume: u8,
    pub voice_priority: u8,
    pub player_priority: u8,
    pub player: u8,
    pub voices: u16,
}

impl Summary {
    fn encode(&self) -> [u8; 14] {
        let [id_low, id_high] = self.sequence_id.to_le_bytes();
        let [bank_low, bank_high] = self.bank_id.to_le_bytes();
        let [waves_low, waves_high] = short_count(self.rejected_waves).to_le_bytes();
        let [patches_low, patches_high] = short_count(self.rejected_instruments).to_le_bytes();
        let [voices_low, voices_high] = self.voices.to_le_bytes();
        [
            id_low,
            id_high,
            bank_low,
            bank_high,
            waves_low,
            waves_high,
            patches_low,
            patches_high,
            self.volume,
            self.voice_priority,
            self.player_priority,
            self.player,
            voices_low,
            voices_high,
        ]
    }

    fn decode(bytes: &[u8]) -> Self {
        let [identity, rejected, playback, voices] = [1, 2, 3, 4].map(|at| word(bytes, at));
        let [volume, voice_priority, player_priority, player] = playback.to_le_bytes();
        Self {
            sequence_id: identity as u16,
            bank_id: (identity >> 16) as u16,
            rejected_waves: rejected & 0xFFFF,
            rejected_instruments: rejected >> 16,
            volume,
            voice_priority,
            player_priority,
            player,
            voices: voices as u16,
        }
    }

    pub(crate) const fn is_in_range(&self) -> bool {
        self.volume <= LOUDEST && self.player < SEQUENCE_PLAYERS
    }
}

#[derive(Debug, Default)]
pub struct SequenceParts<'a> {
    pub summary: Summary,
    pub programs: Vec<Vec<Region>>,
    pub waves: Vec<Wave>,
    pub samples: Vec<i16>,
    pub bytecode: &'a [u8],
}

impl SequenceParts<'_> {
    pub fn push_wave(&mut self, wave: Wave, pcm: &PcmWave) -> Option<u16> {
        let index = u16::try_from(self.waves.len()).ok()?;
        self.waves.push(wave.append(pcm, &mut self.samples)?);
        Some(index)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Sections {
    regions: usize,
    waves: usize,
    bytecode: usize,
    samples: usize,
}

#[derive(Clone, PartialEq, Eq)]
pub struct PreparedSequence {
    bytes: Vec<u8>,
    sections: Sections,
}

impl fmt::Debug for PreparedSequence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedSequence")
            .field("summary", &self.summary())
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

impl Sections {
    fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEADER_LEN || !bytes.starts_with(&MAGIC) {
            return None;
        }
        let after = |start: usize, count: u32, size: usize| {
            let count = usize::try_from(count).ok()?;
            start.checked_add(count.checked_mul(size)?)
        };
        let regions = after(HEADER_LEN, word(bytes, 4) >> 16, PROGRAM_LEN)?;
        let waves = after(regions, word(bytes, 5), REGION_LEN)?;
        let bytecode = after(waves, word(bytes, 6), WAVE_LEN)?;
        let samples = after(bytecode, word(bytes, 7), 1)?;
        (samples <= bytes.len()).then_some(Self {
            regions,
            waves,
            bytecode,
            samples,
        })
    }
}

impl PreparedSequence {
    pub fn encode(parts: &SequenceParts<'_>) -> Option<Self> {
        let regions = parts.programs.iter().map(Vec::len).sum::<usize>();
        let programs = u16::try_from(parts.programs.len()).ok()?;
        let mut bytes = Vec::with_capacity(
            HEADER_LEN
                + parts.programs.len() * PROGRAM_LEN
                + regions * REGION_LEN
                + parts.waves.len() * WAVE_LEN
                + parts.bytecode.len()
                + parts.samples.len() * 2,
        );
        bytes.extend(MAGIC);
        bytes.extend(parts.summary.encode());
        bytes.extend(programs.to_le_bytes());
        for section in [regions, parts.waves.len(), parts.bytecode.len()] {
            bytes.extend(count(section).to_le_bytes());
        }
        let mut end = 0;
        for program in &parts.programs {
            end += program.len();
            bytes.extend(count(end).to_le_bytes());
        }
        bytes.extend(parts.programs.iter().flatten().flat_map(Region::encode));
        bytes.extend(parts.waves.iter().flat_map(Wave::encode));
        bytes.extend(parts.bytecode);
        bytes.extend(parts.samples.iter().flat_map(|s| s.to_le_bytes()));
        Self::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let sections = Sections::of(&bytes)?;
        let sequence = Self { bytes, sections };
        sequence.is_consistent().then_some(sequence)
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub const fn byte_len(&self) -> usize {
        self.bytes.len()
    }

    pub fn summary(&self) -> Summary {
        Summary::decode(&self.bytes)
    }

    pub fn sequence_id(&self) -> u16 {
        self.summary().sequence_id
    }

    pub fn bank_id(&self) -> u16 {
        self.summary().bank_id
    }

    pub fn rejected_waves(&self) -> u32 {
        self.summary().rejected_waves
    }

    pub fn rejected_instruments(&self) -> u32 {
        self.summary().rejected_instruments
    }

    pub fn bytecode(&self) -> &[u8] {
        &self.bytes[self.sections.bytecode..self.sections.samples]
    }

    pub fn samples(&self) -> &[[u8; 2]] {
        self.bytes[self.sections.samples..].as_chunks().0
    }

    pub fn wave(&self, index: u16) -> Option<Wave> {
        self.wave_table()
            .get(usize::from(index))
            .and_then(Wave::decode)
    }

    pub fn resolve(&self, program: u16, key: u8) -> Option<NotePatch> {
        let program = usize::from(program);
        let end = self.program_ends().get(program)?;
        let start = program
            .checked_sub(1)
            .and_then(|previous| self.program_ends().get(previous))
            .map_or(0, |raw| u32::from_le_bytes(*raw));
        self.region_table()
            .get(start as usize..u32::from_le_bytes(*end) as usize)?
            .iter()
            .map(Region::decode)
            .find(|region| (region.low_key..=region.high_key).contains(&key))
            .map(|region| region.patch)
    }

    fn program_ends(&self) -> &[[u8; PROGRAM_LEN]] {
        self.bytes[HEADER_LEN..self.sections.regions].as_chunks().0
    }

    fn region_table(&self) -> &[[u8; REGION_LEN]] {
        self.bytes[self.sections.regions..self.sections.waves]
            .as_chunks()
            .0
    }

    fn wave_table(&self) -> &[[u8; WAVE_LEN]] {
        self.bytes[self.sections.waves..self.sections.bytecode]
            .as_chunks()
            .0
    }

    fn is_consistent(&self) -> bool {
        let regions = self.region_table().len();
        let samples = self.samples().len();
        let mut previous = 0;
        self.summary().is_in_range()
            && self.program_ends().iter().all(|raw| {
                let end = u32::from_le_bytes(*raw) as usize;
                let ordered = previous <= end && end <= regions;
                previous = end;
                ordered
            })
            && self
                .wave_table()
                .iter()
                .all(|raw| Wave::decode(raw).is_some_and(|wave| wave.fits(samples)))
    }
}
