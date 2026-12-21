use alloc::vec::Vec;
use core::fmt;

use playdqmj1_core::formats::audio::sbnk::NotePatch;
use playdqmj1_core::formats::audio::wave::PcmWave;

const MAGIC: [u8; 4] = *b"SEQ1";
const HEADER_LEN: usize = 32;
const PROGRAM_LEN: usize = 4;
const REGION_LEN: usize = 12;
const WAVE_LEN: usize = 16;
const PCM_ONE: f32 = 32_768.0;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave {
    pub start: u32,
    pub len: u32,
    pub loop_start: u32,
    pub sample_rate: u16,
    pub source_bits: u8,
    pub loops: bool,
}

impl Wave {
    fn encode(&self) -> [u8; WAVE_LEN] {
        let mut out = [0; WAVE_LEN];
        out[0..4].copy_from_slice(&self.start.to_le_bytes());
        out[4..8].copy_from_slice(&self.len.to_le_bytes());
        out[8..12].copy_from_slice(&self.loop_start.to_le_bytes());
        out[12..14].copy_from_slice(&self.sample_rate.to_le_bytes());
        out[14] = self.source_bits;
        out[15] = u8::from(self.loops);
        out
    }

    fn decode(bytes: &[u8; WAVE_LEN]) -> Self {
        Self {
            start: word(bytes, 0),
            len: word(bytes, 1),
            loop_start: word(bytes, 2),
            sample_rate: u16::from_le_bytes([bytes[12], bytes[13]]),
            source_bits: bytes[14],
            loops: bytes[15] != 0,
        }
    }

    const fn fits(&self, samples: usize) -> bool {
        self.len > 0
            && self.sample_rate > 0
            && self.start as u64 + self.len as u64 <= samples as u64
            && (!self.loops || self.loop_start < self.len)
    }

    pub fn bits_between(&self, start: usize, end: usize) -> u64 {
        let end = if self.loops {
            end
        } else {
            end.min(self.len as usize)
        };
        end.saturating_sub(start) as u64 * u64::from(self.source_bits)
    }

    pub fn view<'a>(&self, samples: &'a [[u8; 2]]) -> Option<WaveView<'a>> {
        let start = self.start as usize;
        Some(WaveView {
            samples: samples.get(start..start + self.len as usize)?,
            loop_start: self.loop_start as usize,
            loops: self.loops,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WaveView<'a> {
    samples: &'a [[u8; 2]],
    pub loop_start: usize,
    pub loops: bool,
}

impl WaveView<'_> {
    pub const fn len(&self) -> usize {
        self.samples.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn at(&self, index: usize) -> f32 {
        f32::from(i16::from_le_bytes(self.samples[index])) / PCM_ONE
    }
}

#[derive(Debug, Default)]
pub struct SequenceParts<'a> {
    pub sequence_id: u16,
    pub bank_id: u16,
    pub rejected_waves: u32,
    pub rejected_instruments: u32,
    pub programs: Vec<Vec<Region>>,
    pub waves: Vec<Wave>,
    pub samples: Vec<i16>,
    pub bytecode: &'a [u8],
}

impl SequenceParts<'_> {
    pub fn push_wave(&mut self, pcm: &PcmWave, source_bits: u8) {
        self.waves.push(Wave {
            start: count(self.samples.len()),
            len: count(pcm.samples.len()),
            loop_start: count(pcm.loop_start),
            sample_rate: pcm.sample_rate.max(1),
            source_bits,
            loops: pcm.loops,
        });
        self.samples.extend(&pcm.samples);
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
            .field("sequence_id", &self.sequence_id())
            .field("bank_id", &self.bank_id())
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    bytes
        .get(index * 4..)
        .and_then(<[u8]>::first_chunk::<4>)
        .map_or(0, |raw| u32::from_le_bytes(*raw))
}

fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

impl Sections {
    fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEADER_LEN || !bytes.starts_with(&MAGIC) {
            return None;
        }
        let after = |start: usize, index: usize, size: usize| {
            let count = usize::try_from(word(bytes, index)).ok()?;
            start.checked_add(count.checked_mul(size)?)
        };
        let regions = after(HEADER_LEN, 4, PROGRAM_LEN)?;
        let waves = after(regions, 5, REGION_LEN)?;
        let bytecode = after(waves, 6, WAVE_LEN)?;
        let samples = after(bytecode, 7, 1)?;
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
        let mut bytes = Vec::with_capacity(
            HEADER_LEN
                + parts.programs.len() * PROGRAM_LEN
                + regions * REGION_LEN
                + parts.waves.len() * WAVE_LEN
                + parts.bytecode.len()
                + parts.samples.len() * 2,
        );
        bytes.extend(MAGIC);
        bytes.extend(parts.sequence_id.to_le_bytes());
        bytes.extend(parts.bank_id.to_le_bytes());
        bytes.extend(parts.rejected_waves.to_le_bytes());
        bytes.extend(parts.rejected_instruments.to_le_bytes());
        for section in [
            parts.programs.len(),
            regions,
            parts.waves.len(),
            parts.bytecode.len(),
        ] {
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

    pub fn sequence_id(&self) -> u16 {
        word(&self.bytes, 1) as u16
    }

    pub fn bank_id(&self) -> u16 {
        (word(&self.bytes, 1) >> 16) as u16
    }

    pub fn rejected_waves(&self) -> u32 {
        word(&self.bytes, 2)
    }

    pub fn rejected_instruments(&self) -> u32 {
        word(&self.bytes, 3)
    }

    pub fn bytecode(&self) -> &[u8] {
        &self.bytes[self.sections.bytecode..self.sections.samples]
    }

    pub fn samples(&self) -> &[[u8; 2]] {
        self.bytes[self.sections.samples..].as_chunks().0
    }

    pub fn wave(&self, index: u16) -> Option<Wave> {
        self.wave_table().get(usize::from(index)).map(Wave::decode)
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
        self.program_ends().iter().all(|raw| {
            let end = u32::from_le_bytes(*raw) as usize;
            let ordered = previous <= end && end <= regions;
            previous = end;
            ordered
        }) && self
            .wave_table()
            .iter()
            .all(|raw| Wave::decode(raw).fits(samples))
    }
}
