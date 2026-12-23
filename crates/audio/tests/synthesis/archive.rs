const FILE_ALIGN: usize = 0x20;
const HEADER_LEN: usize = 0x40;
const INFO_HEADER_LEN: usize = 0x40;
const STRM_DATA_AT: usize = 0x68;
const NO_ARCHIVE: u16 = 0xFFFF;

#[derive(Debug, Clone)]
pub struct Wave {
    pub encoding: u8,
    pub loops: bool,
    pub timer: u16,
    pub loop_start: u16,
    pub data: Vec<u8>,
}

impl Wave {
    fn length_words(&self) -> usize {
        (self.data.len() / 4).saturating_sub(usize::from(self.loop_start))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Patch {
    pub kind: u8,
    pub wave: u16,
    pub base_key: u8,
    pub pan: u8,
}

fn u32_bytes(value: usize) -> [u8; 4] {
    u32::try_from(value).unwrap_or(u32::MAX).to_le_bytes()
}

fn block_header(magic: [u8; 4], size: usize) -> Vec<u8> {
    [magic, u32_bytes(size)].concat()
}

fn nitro_header(magic: [u8; 4], total: usize) -> Vec<u8> {
    let mut out = magic.to_vec();
    out.extend([0xFF, 0xFE, 0, 1]);
    out.extend(u32_bytes(total));
    out.extend([0x10, 0, 1, 0]);
    out
}

pub fn sseq(bytecode: &[u8]) -> Vec<u8> {
    let mut out = nitro_header(*b"SSEQ", 28 + bytecode.len());
    out.extend(block_header(*b"DATA", 12 + bytecode.len()));
    out.extend(u32_bytes(28));
    out.extend(bytecode);
    out
}

impl Patch {
    pub fn record(self) -> Vec<u8> {
        let [low, high] = self.wave.to_le_bytes();
        vec![low, high, 0, 0, self.base_key, 127, 127, 127, 127, self.pan]
    }

    pub fn entry(self) -> Vec<u8> {
        [vec![self.kind, 0], self.record()].concat()
    }
}

pub fn sbnk(records: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut start = 60 + records.len() * 4;
    let mut out = u32_bytes(records.len()).to_vec();
    for (kind, record) in records {
        let offset = u32_bytes(start);
        out.extend([*kind, offset[0], offset[1], 0]);
        start += record.len();
    }
    out.extend(records.iter().flat_map(|(_, record)| record));
    sbnk_of(&out)
}

pub fn sbnk_of(body: &[u8]) -> Vec<u8> {
    let total = 56 + body.len();
    let mut out = nitro_header(*b"SBNK", total);
    out.extend(block_header(*b"DATA", total - 16));
    out.extend([0; 32]);
    out.extend(body);
    out
}

pub fn swar(waves: &[Wave]) -> Vec<u8> {
    let mut start = 60 + waves.len() * 4;
    let total = start + waves.iter().map(|w| 12 + w.data.len()).sum::<usize>();
    let mut out = nitro_header(*b"SWAR", total);
    out.extend(block_header(*b"DATA", total - 16));
    out.extend([0; 32]);
    out.extend(u32_bytes(waves.len()));
    for wave in waves {
        out.extend(u32_bytes(start));
        start += 12 + wave.data.len();
    }
    for wave in waves {
        out.extend([wave.encoding, u8::from(wave.loops)]);
        out.extend([0, 0]);
        out.extend(wave.timer.to_le_bytes());
        out.extend(wave.loop_start.to_le_bytes());
        out.extend(u32_bytes(wave.length_words()));
        out.extend(&wave.data);
    }
    out
}

#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub volume: u8,
    pub voice_priority: u8,
    pub player_priority: u8,
    pub player: u8,
    pub voices: u16,
    pub has_bank: bool,
    pub archives: u8,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            volume: 127,
            voice_priority: 64,
            player_priority: 64,
            player: 0,
            voices: 0,
            has_bank: true,
            archives: 1,
        }
    }
}

type InfoLists = [Vec<Vec<u8>>; 8];

fn info_block(lists: &InfoLists) -> Vec<u8> {
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for records in lists {
        let start = INFO_HEADER_LEN + body.len();
        offsets.extend(u32_bytes(start));
        body.extend(u32_bytes(records.len()));
        let mut at = start + 4 + records.len() * 4;
        for record in records {
            body.extend(u32_bytes(if record.is_empty() { 0 } else { at }));
            at += record.len();
        }
        body.extend(records.concat());
    }
    let mut out = block_header(*b"INFO", INFO_HEADER_LEN + body.len());
    out.extend(offsets);
    out.resize(INFO_HEADER_LEN, 0);
    out.extend(body);
    out
}

fn sequence_lists(place: Place) -> InfoLists {
    let sequence = [
        &[0; 6][..],
        &[place.volume, place.voice_priority],
        &[place.player_priority, place.player, 0, 0],
    ];
    let slot = |slot| {
        if slot < place.archives {
            u16::from(slot)
        } else {
            NO_ARCHIVE
        }
    };
    let slots = [0, 1, 2, 3].map(|index| slot(index).to_le_bytes());
    let bank = [&[1, 0, 0, 0][..], slots.as_flattened()];
    let mut players = vec![Vec::new(); usize::from(place.player)];
    players.push([&[1, 0][..], &place.voices.to_le_bytes(), &[0; 4]].concat());
    [
        vec![sequence.concat()],
        Vec::new(),
        if place.has_bank {
            vec![bank.concat()]
        } else {
            Vec::new()
        },
        (0..place.archives)
            .map(|index| vec![2 + index, 0, 0, 0])
            .collect(),
        players,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ]
}

#[derive(Debug, Clone, Copy)]
pub struct StreamPlace {
    pub volume: u8,
    pub priority: u8,
    pub player: u8,
}

#[derive(Debug, Clone)]
pub struct Strm {
    pub encoding: u8,
    pub loops: bool,
    pub clock: u16,
    pub loop_start: u32,
    pub blocks: Vec<(usize, Vec<Vec<u8>>)>,
}

impl Strm {
    pub fn file(&self) -> Vec<u8> {
        let shape = |block: Option<&(usize, Vec<Vec<u8>>)>| {
            block.map_or((0, 0, 0), |(samples, channels)| {
                (
                    *samples,
                    channels.len(),
                    channels.first().map_or(0, Vec::len),
                )
            })
        };
        let (samples, channels, len) = shape(self.blocks.first());
        let (last_samples, _, last_len) = shape(self.blocks.last());
        let total = self.blocks.iter().map(|(samples, _)| samples).sum();
        let data = self.blocks.iter().flat_map(|(_, channels)| channels);
        let data = data.flatten().copied().collect::<Vec<u8>>();
        let mut out = nitro_header(*b"STRM", STRM_DATA_AT + data.len());
        out.extend(block_header(*b"HEAD", 0x50));
        out.extend([self.encoding, u8::from(self.loops), channels as u8, 0]);
        out.extend([0, 0]);
        out.extend(self.clock.to_le_bytes());
        out.extend(self.loop_start.to_le_bytes());
        for field in [
            total,
            STRM_DATA_AT,
            self.blocks.len(),
            len,
            samples,
            last_len,
            last_samples,
        ] {
            out.extend(u32_bytes(field));
        }
        out.resize(STRM_DATA_AT - 8, 0);
        out.extend(block_header(*b"DATA", 8 + data.len()));
        out.extend(data);
        out
    }
}

pub fn stream_archive(file: Vec<u8>, place: StreamPlace, players: &[&[u8]]) -> Vec<u8> {
    let StreamPlace {
        volume,
        priority,
        player,
    } = place;
    let mut lists = InfoLists::default();
    lists[6] = players
        .iter()
        .map(|voices| [&[voices.len() as u8][..], voices, &[0xFF; 8]].concat())
        .collect();
    lists[7] = vec![vec![0, 0, 0, 0, volume, priority, player, 0]];
    archive_of(&lists, &[file])
}

pub fn sdat(bytecode: &[u8], patches: &[Patch], waves: &[Wave]) -> Vec<u8> {
    let records: Vec<(u8, Vec<u8>)> = patches.iter().map(|p| (p.kind, p.record())).collect();
    sdat_with_bank(bytecode, &records, waves)
}

pub fn sdat_with_bank(bytecode: &[u8], records: &[(u8, Vec<u8>)], waves: &[Wave]) -> Vec<u8> {
    pack(
        &[sseq(bytecode), sbnk(records), swar(waves)],
        Place::default(),
    )
}

pub fn pack(files: &[Vec<u8>], place: Place) -> Vec<u8> {
    archive_of(&sequence_lists(place), files)
}

fn archive_of(lists: &InfoLists, files: &[Vec<u8>]) -> Vec<u8> {
    let info = info_block(lists);
    let fat_offset = HEADER_LEN + info.len();
    let fat_len = 12 + files.len() * 16;
    let mut fat = block_header(*b"FAT ", fat_len);
    fat.extend(u32_bytes(files.len()));
    let mut data = Vec::new();
    let data_offset = (fat_offset + fat_len).next_multiple_of(FILE_ALIGN);
    for file in files {
        fat.extend(u32_bytes(data_offset + data.len()));
        fat.extend(u32_bytes(file.len()));
        fat.extend([0; 8]);
        data.extend(file);
        data.resize(data.len().next_multiple_of(FILE_ALIGN), 0);
    }
    let mut out = nitro_header(*b"SDAT", data_offset + data.len());
    out.extend([0; 8]);
    for (offset, size) in [(HEADER_LEN, info.len()), (fat_offset, fat_len)] {
        out.extend([u32_bytes(offset), u32_bytes(size)].concat());
    }
    out.resize(HEADER_LEN, 0);
    out.extend(info);
    out.extend(fat);
    out.resize(data_offset, 0);
    out.extend(data);
    out
}
