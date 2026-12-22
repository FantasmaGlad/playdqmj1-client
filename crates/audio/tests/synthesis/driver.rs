use std::borrow::Cow;

use playdqmj1_audio::driver::envelope::{attack_factor, slope};
use playdqmj1_audio::driver::pitch::period;
use playdqmj1_audio::driver::tables::{
    FINE_ATTACK, LINEAR_DB, PITCH, SINE, SQUARE_DB, VOLUME, level,
};
use playdqmj1_audio::driver::{FETCHES_PER_TICK, Setup, Tally};
use playdqmj1_audio::{PreparedSequence, extract_sequence};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::nds::Rom;

use crate::archive::sdat;
use crate::trace::{Bench, Piece, Trace, digest};
use crate::{PSG_KIND, extract, patch};

const PIECES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/synthesis/pieces");
const BANK: &str = include_str!("bank.txt");
const EUR_TRACES: &str = include_str!("eur_traces.txt");
const EUR_TICKS: u32 = 11_518;

fn words<T: Copy, const N: usize>(values: &[T], bytes: fn(T) -> [u8; N]) -> String {
    let bytes: Vec<u8> = values.iter().flat_map(|value| bytes(*value)).collect();
    digest(&bytes)
}

#[test]
fn the_tables_hold_the_values_of_the_console() {
    assert_eq!(words(&SQUARE_DB, i16::to_le_bytes), "87aca40b6aa41763");
    assert_eq!(words(&LINEAR_DB, i16::to_le_bytes), "f66bd47232f5f71a");
    assert_eq!(words(&SINE, i8::to_le_bytes), "73192e8f2290418d");
    assert_eq!(words(&PITCH, u16::to_le_bytes), "bd67668046ba9466");
    assert_eq!(digest(&VOLUME), "23f9a4739634a8ef");
    assert_eq!(digest(&FINE_ATTACK), "e4816e101861ac18");
}

#[test]
fn slopes_levels_and_periods_match_the_code_of_the_console() {
    let slopes: Vec<u16> = (0..=u8::MAX).map(slope).collect();
    assert_eq!(words(&slopes, u16::to_le_bytes), "c0245319b7c36ae8");
    let attacks: Vec<u8> = (0..128).map(attack_factor).collect();
    assert_eq!(digest(&attacks), "aedc29725898698a");
    let levels: Vec<u16> = (-800..50).map(level).collect();
    assert_eq!(words(&levels, u16::to_le_bytes), "6f215fafe187949a");
    let periods: Vec<u16> = [1, 16, 500, 1_047, 8_006, 40_000, 65_535]
        .into_iter()
        .flat_map(|base| {
            (-30_000..=30_000)
                .step_by(137)
                .map(move |pitch| period(base, pitch))
        })
        .collect();
    assert_eq!(words(&periods, u16::to_le_bytes), "294c9aca3f2b7195");
}

#[test]
fn every_piece_writes_the_registers_of_the_console() -> Result<(), String> {
    let mut played = 0;
    for entry in std::fs::read_dir(PIECES).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let steps = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let (trace, expected) = Piece::run(&[BANK, &steps].concat())?;
        assert_eq!(trace, expected, "{name}");
        played += 1;
    }
    assert_eq!(played, 28);
    Ok(())
}

fn held_square(bytecode: &[u8]) -> Result<PreparedSequence, String> {
    let archive = sdat(bytecode, &[patch(PSG_KIND)], &[]);
    extract(&archive, 0).map_err(|e| e.to_string())
}

fn tally_after_a_tick(bytecode: &[u8]) -> Result<(bool, Tally), String> {
    let mut bench = Bench::default();
    let setup = Setup {
        slot: 0,
        voices: 0,
        priority: 64,
    };
    bench.play(0, held_square(bytecode)?, setup, 0)?;
    bench.advance(1);
    let driver = bench.driver();
    Ok((driver.is_active(0), driver.tally()))
}

#[test]
fn a_sequence_that_never_waits_is_stopped_and_counted() -> Result<(), String> {
    for endless in [&[0x94, 0, 0, 0][..], &[0xD4, 0, 0xC1, 90, 0xFC]] {
        let (active, tally) = tally_after_a_tick(endless)?;
        assert!(!active);
        assert_eq!(tally.halted_sequences, 1);
    }
    let longest = usize::try_from(FETCHES_PER_TICK).map_err(|e| e.to_string())?;
    for (padding, expected) in [(longest - 2, (true, 0)), (longest - 1, (false, 1))] {
        let (active, tally) = tally_after_a_tick(&waits_after(padding))?;
        assert_eq!((active, tally.halted_sequences), expected);
    }
    Ok(())
}

fn waits_after(padding: usize) -> Vec<u8> {
    [&vec![0x90; padding][..], &[0x80, 9]].concat()
}

#[test]
fn the_players_share_the_reading_time_of_a_tick() -> Result<(), String> {
    let half = usize::try_from(FETCHES_PER_TICK / 2).map_err(|e| e.to_string())?;
    for (padding, expected) in [(half - 2, (true, true, 0)), (half - 1, (true, false, 1))] {
        let mut bench = Bench::default();
        for player in 0..2 {
            let setup = Setup {
                slot: 0,
                voices: 0,
                priority: 64,
            };
            bench.play(player, held_square(&waits_after(padding))?, setup, 0)?;
        }
        bench.advance(1);
        let driver = bench.driver();
        let halted = driver.tally().halted_sequences;
        assert_eq!((driver.is_active(0), driver.is_active(1), halted), expected);
    }
    Ok(())
}

#[test]
fn a_track_that_leaves_its_data_ends() -> Result<(), String> {
    for truncated in [
        &[][..],
        &[0x90],
        &[60],
        &[60, 127],
        &[60, 127, 0x80],
        &[0x80, 0xFF, 0xFF],
        &[0x94, 0xFF, 0xFF, 0xFF],
        &[0x95, 1],
        &[0xA0, 0xC4, 0, 0, 1],
        &[0xFE],
        &[0xFE, 3],
    ] {
        let (active, tally) = tally_after_a_tick(truncated)?;
        assert!(!active, "{truncated:02x?}");
        assert_eq!(tally, Tally::default());
    }
    Ok(())
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn every_sequence_of_the_game_writes_the_registers_of_the_console() -> Result<(), String> {
    let path = std::env::var_os("PLAYDQMJ1_ROM_EUR").ok_or("PLAYDQMJ1_ROM_EUR is not set")?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rom = Rom::parse(&bytes).map_err(|e| e.to_string())?;
    let archive = rom
        .nitrofs()
        .file_by_path(rom.profile().sdat_path)
        .ok_or("the ROM has no sound archive")?
        .map_err(|e| e.to_string())?;
    let sounds = Sdat::parse(archive).map_err(|e| e.to_string())?;
    let mut played = 0;
    for line in EUR_TRACES.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [index, writes, expected] = fields[..] else {
            return Err(format!("unreadable reference: {line}"));
        };
        let index = index.parse().map_err(|_| line.to_owned())?;
        let sequence = extract_sequence(sounds.index(), index, |range| {
            archive.get(range).map(Cow::Borrowed)
        })
        .map_err(|e| format!("sequence {index}: {e}"))?;
        let summary = sequence.summary();
        let setup = Setup {
            slot: 0,
            voices: summary.voices,
            priority: summary.voice_priority,
        };
        let attenuation = LINEAR_DB[usize::from(summary.volume)];
        let mut bench = Bench::default();
        bench.play(0, sequence, setup, attenuation)?;
        bench.advance(EUR_TICKS);
        let expected = Trace {
            writes: writes.parse().map_err(|_| line.to_owned())?,
            digest: expected.to_owned(),
        };
        assert_eq!(bench.trace(), expected, "sequence {index}");
        played += 1;
    }
    assert_eq!(played, 180);
    Ok(())
}
