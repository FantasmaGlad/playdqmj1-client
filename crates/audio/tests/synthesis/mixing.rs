use std::sync::Arc;

use playdqmj1_audio::driver::clock::TICK_CYCLES;
use playdqmj1_audio::driver::{Driver, Setup};
use playdqmj1_audio::render::{Clock, ConsoleMixer, Playhead};
use playdqmj1_audio::sounds::Sounds;
use playdqmj1_audio::timeline::{Moment, Timeline};
use playdqmj1_audio::{AudioCommand, AudioQuality, MasterVolume};

use crate::archive::{Patch, Wave, sdat};
use crate::trace::{Bench, Piece};
use crate::{
    BASE_KEY, NOISE_KIND, PCM16, PSG_KIND, QUALITIES, SAMPLE_RATE, WAVE_KIND, extract, held_note,
    patch, player_of, render, start, timer_of,
};

const SETTLED: usize = 4_096;
const HOUR: u64 = 3_600;
const SCENE: &str = include_str!("scene.txt");

pub fn pcm16(hertz: f64, loop_start: u16, samples: &[i16]) -> Wave {
    Wave {
        encoding: PCM16,
        loops: true,
        timer: timer_of(hertz),
        loop_start,
        data: samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
    }
}

pub fn channel(pcm: &[f32], side: usize) -> Vec<f32> {
    pcm.iter().skip(side).step_by(2).copied().collect()
}

pub fn peak(samples: &[f32]) -> f32 {
    let levels = samples.iter().map(|level| level.abs());
    levels.fold(0.0, f32::max)
}

fn rising_edges(samples: &[f32]) -> usize {
    samples
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count()
}

fn square(half_period: usize) -> Vec<i16> {
    let mut samples = vec![16_384i16; half_period];
    samples.resize(half_period * 2, -16_384);
    samples
}

const fn tolerance(quality: AudioQuality) -> f32 {
    match quality {
        AudioQuality::Classic => 1.0 / 512.0,
        AudioQuality::High | AudioQuality::Ultra => 1.0 / 65_536.0,
    }
}

#[test]
fn every_pan_shares_the_level_by_the_linear_law_of_the_console() {
    let wave = pcm16(24_000.0, 0, &[16_384; 64]);
    for quality in QUALITIES {
        for (pan, right) in [(0, 0), (32, 32), (64, 64), (96, 96), (126, 126), (127, 128)] {
            let mut placed = patch(WAVE_KIND);
            placed.pan = pan;
            let waves = [wave.clone()];
            let mut player = player_of(quality, &held_note(BASE_KEY), &[placed], &waves);
            render(&mut player, SETTLED);
            let pcm = render(&mut player, 256);
            let shares = [128 - right, right].map(|share: u8| f32::from(share) / 256.0);
            for (side, share) in shares.into_iter().enumerate() {
                for level in channel(&pcm, side) {
                    let error = (level - share).abs();
                    assert!(
                        error <= tolerance(quality),
                        "{quality:?} {pan} {side}: {level}"
                    );
                }
            }
        }
    }
}

#[test]
fn every_divider_of_the_console_lowers_the_level_the_same_way() {
    for quality in QUALITIES {
        for (velocity, expected) in [(127, 1.0), (90, 0.502_2), (40, 0.099_2), (20, 0.024_8)] {
            let bytecode = [BASE_KEY, velocity, 0xFF, 0x7F, 0x80, 0xFF, 0x7F, 0xFF];
            let wave = pcm16(24_000.0, 0, &[32_640; 64]);
            let mut player = player_of(quality, &bytecode, &[patch(WAVE_KIND)], &[wave]);
            render(&mut player, SETTLED);
            for level in render(&mut player, 64) {
                let error = (level * 2.0 / (32_640.0 / 32_768.0) - expected).abs();
                assert!(error < 0.006, "{quality:?} {velocity}: {level}");
            }
        }
    }
}

#[test]
fn a_note_sounds_at_the_pitch_of_its_key() {
    for quality in QUALITIES {
        for (kind, note, hertz) in [
            (WAVE_KIND, BASE_KEY - 12, 187),
            (WAVE_KIND, BASE_KEY, 375),
            (WAVE_KIND, BASE_KEY + 12, 750),
            (PSG_KIND, 69, 440),
            (PSG_KIND, 81, 880),
        ] {
            let wave = pcm16(24_000.0, 0, &square(32));
            let mut player = player_of(quality, &held_note(note), &[patch(kind)], &[wave]);
            render(&mut player, SETTLED);
            let left = channel(&render(&mut player, SAMPLE_RATE as usize), 0);
            let edges = rising_edges(&left);
            assert!(edges.abs_diff(hertz) <= 1, "{quality:?} {note}: {edges} Hz");
        }
    }
}

#[test]
fn the_console_stream_is_the_same_at_every_output_rate() -> Result<(), String> {
    for units_per_cycle in [1, 8_000, 44_100, 48_000, 192_000] {
        let (stream, expected) = Piece::stream(SCENE, units_per_cycle)?;
        assert_eq!(stream, expected, "{units_per_cycle}");
    }
    let (trace, expected) = Piece::run(SCENE)?;
    assert_eq!(trace, expected);
    Ok(())
}

#[test]
fn after_an_hour_the_ticks_follow_the_formula_at_every_rate() {
    for rate in [
        8_000, 11_025, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 192_000,
    ] {
        for block in [1, 128, 441, 1_000] {
            if block == 1 && rate > 8_000 {
                continue;
            }
            let mut timeline = Timeline::new(Clock::new(rate));
            let (mut ticks, mut game_frames) = (0u64, 0u64);
            let mut left = HOUR * u64::from(rate);
            while left > 0 {
                match timeline.next(block.min(left as usize)) {
                    Moment::Output { frames, .. } => left -= frames as u64,
                    Moment::Event {
                        tick, game_frame, ..
                    } => {
                        ticks += u64::from(tick);
                        game_frames += u64::from(game_frame);
                    }
                }
            }
            let last_frame = HOUR * u64::from(rate) - 1;
            let due = |cycles: u64| last_frame * 33_513_982 / (u64::from(rate) * cycles) + 1;
            assert_eq!(ticks, due(174_592), "{rate} Hz by {block}");
            assert_eq!(game_frames, due(560_190), "{rate} Hz by {block}");
        }
    }
}

#[test]
fn a_sequence_sounds_one_tick_after_the_game_frame_that_starts_it() {
    for quality in QUALITIES {
        let wave = pcm16(24_000.0, 0, &[16_384; 64]);
        let mut player = player_of(quality, &held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
        let left = channel(&render(&mut player, 1_024), 0);
        let first = left.iter().position(|level| *level > 0.125);
        assert!(
            first.is_some_and(|at| (276..=284).contains(&at)),
            "{quality:?}: {first:?}"
        );
    }
}

#[test]
fn a_square_of_the_last_code_never_rises() {
    for quality in QUALITIES {
        let mut voice = patch(PSG_KIND);
        voice.wave = 7;
        let mut player = player_of(quality, &held_note(BASE_KEY), &[voice], &[]);
        render(&mut player, SETTLED);
        for level in render(&mut player, 2_048) {
            assert!((level + 0.5).abs() <= tolerance(quality), "{level}");
        }
    }
}

const ALONE: Setup = Setup {
    slot: 0,
    voices: 0,
    priority: 64,
};

#[test]
fn a_looped_wave_restarts_at_its_loop_point() -> Result<(), String> {
    const LEN: usize = 48;
    const LOOP_START: usize = 20;
    let samples: Vec<i16> = (0..48).map(|i| 4_096 + i * 512).collect();
    let one_per_console_sample = Wave {
        timer: 512,
        ..pcm16(24_000.0, 10, &samples)
    };
    let archive = sdat(
        &held_note(BASE_KEY),
        &[patch(WAVE_KIND)],
        &[one_per_console_sample],
    );
    let sequence = extract(&archive, 0).map_err(|e| e.to_string())?;
    let mut bench = Bench::with_stream(1);
    bench.play(0, sequence, ALONE, 0)?;
    bench.advance(20);
    let stream = bench.console_stream().iter();
    let sounding: Vec<i16> = stream.map(|s| s[0]).skip_while(|s| *s == 0).collect();
    assert!(sounding.len() > 3_000);
    for (at, level) in sounding.into_iter().enumerate() {
        let walked = match at.checked_sub(LEN) {
            Some(past) => LOOP_START + past % (LEN - LOOP_START),
            None => at,
        };
        assert_eq!(level, samples[walked] / 128, "{at}");
    }
    Ok(())
}

#[test]
fn the_noise_repeats_after_32767_steps_and_no_sooner() -> Result<(), String> {
    const PERIOD: i64 = 32_767;
    let archive = sdat(&held_note(BASE_KEY), &[patch(NOISE_KIND)], &[]);
    let sequence = extract(&archive, 0).map_err(|e| e.to_string())?;
    let mut bench = Bench::default();
    bench.play(0, sequence, ALONE, 0)?;
    bench.advance(2);
    let tick = u64::from(TICK_CYCLES);
    let mut mixer = ConsoleMixer::new(Clock::new(1), tick);
    mixer.follow(bench.driver().registers(), &Sounds::new());
    let Some(mut noise) = mixer.heads().into_iter().find(Playhead::is_sounding) else {
        return Err(String::from("the noise is silent"));
    };
    let levels: Vec<i16> = (0..PERIOD * 2)
        .map(|step| noise.shape.enter(step))
        .collect();
    let (first, second) = levels.split_at(levels.len() / 2);
    assert_eq!(first, second);
    assert_eq!(first.iter().filter(|level| **level < 0).count(), 1 << 14);
    for divisor in [7, 31, 151] {
        let shorter = first.len() / divisor;
        assert_ne!(first[..shorter], first[shorter..shorter * 2]);
    }
    Ok(())
}

#[test]
fn a_held_generator_keeps_its_phase_and_never_overflows() -> Result<(), String> {
    const HOUR_IN_TICKS: i64 = 691_042;
    let highest = [0xC5, 127, 0xC4, 127, 0xC7, 0];
    let held = [127, 127, 0, 0x81, 1, 127, 127, 0, 0x80, 0xFF, 0x7F, 0xFF];
    let voices = [PSG_KIND, NOISE_KIND].map(patch);
    let archive = sdat(&[&highest[..], &held].concat(), &voices, &[]);
    let sequence = Arc::new(extract(&archive, 0).map_err(|e| e.to_string())?);
    let mut sounds = Sounds::new();
    let slot = sounds.insert(Arc::clone(&sequence));
    let setup = Setup {
        slot: slot.ok_or("every sound slot is taken")?,
        ..ALONE
    };
    let mut driver = Driver::new();
    driver.prepare(0, setup, &sequence);
    driver.start(0);
    let tick = u64::from(TICK_CYCLES);
    let mut mixer = ConsoleMixer::new(Clock::new(1), tick);
    for _ in 0..2 {
        driver.tick(&sounds, &mut |_| ());
    }
    mixer.follow(driver.registers(), &sounds);
    let sounding = |mixer: &ConsoleMixer| {
        let heads = mixer.heads().into_iter();
        heads
            .filter(Playhead::is_sounding)
            .map(|head| head.step())
            .collect::<Vec<i64>>()
    };
    assert_eq!(sounding(&mixer), [-1, -1]);
    for _ in 0..400 {
        mixer.pass(tick);
    }
    assert!(sounding(&mixer).iter().all(|step| *step < 1 << 21));
    let Some(square) = mixer.heads().into_iter().find(Playhead::is_sounding) else {
        unreachable!("the square sounds");
    };
    let mut held = square;
    let steps_per_tick = i64::from(TICK_CYCLES / 2 / 16);
    for ticks in 1..=HOUR_IN_TICKS {
        held.advance(steps_per_tick << 32);
        let walked = square.step() + ticks * steps_per_tick;
        assert_eq!((held.step() - walked) % 8, 0);
    }
    assert!(held.step() < 1 << 21);
    Ok(())
}

fn busy_player(quality: AudioQuality) -> playdqmj1_audio::AudioPlayer {
    let voices = [
        (WAVE_KIND, 20),
        (PSG_KIND, 64),
        (NOISE_KIND, 90),
        (WAVE_KIND, 127),
    ];
    let patches = voices.map(|(kind, pan)| Patch { pan, ..patch(kind) });
    let bytecode = [
        0xFE, 3, 0, 0x93, 1, 41, 0, 0, 0xC7, 0, 0xE1, 180, 0, 0xCA, 40, 0xCD, 2, 0xCB, 18, 0xD4, 0,
        64, 100, 12, 0x80, 8, 0xC4, 40, 67, 90, 6, 0x80, 6, 0xC4, 0, 0x81, 1, 72, 80, 9, 0xFC,
        0xC7, 0, 0x81, 2, 0xD4, 0, 60, 127, 2, 0x80, 4, 0x81, 3, 72, 110, 9, 0x80, 7, 0x81, 2,
        0xFC,
    ];
    player_of(
        quality,
        &bytecode,
        &patches,
        &[pcm16(22_050.0, 0, &square(25))],
    )
}

#[test]
fn the_sound_does_not_depend_on_the_block_size() {
    let play = |first: AudioQuality, second: AudioQuality, frames: usize| -> Vec<u32> {
        let mut player = busy_player(first);
        let mut pcm = Vec::new();
        for block in 0..24_576 / frames {
            match block * frames {
                8_192 => assert!(player.apply(AudioCommand::SetQuality(second)).is_none()),
                16_384 => {
                    let mute = AudioCommand::SetMasterVolume(MasterVolume::MUTE);
                    assert!(player.apply(mute).is_none());
                }
                _ => {}
            }
            pcm.extend(render(&mut player, frames));
        }
        for side in 0..2 {
            for part in [2_048..8_192, 10_240..16_384] {
                let loudest = peak(&channel(&pcm, side)[part]);
                assert!(loudest > 0.05, "{first:?} {second:?} {side}: {loudest}");
            }
        }
        pcm.into_iter().map(f32::to_bits).collect()
    };
    for first in QUALITIES {
        for second in QUALITIES {
            let whole = play(first, second, 1_024);
            assert_eq!(whole.len(), 49_152);
            for frames in [1, 128] {
                let blocks = play(first, second, frames);
                let differs = blocks.iter().zip(&whole).position(|(a, b)| a != b);
                assert_eq!(differs, None, "{first:?} then {second:?} by {frames}");
            }
        }
    }
}

#[test]
fn a_mute_during_play_ends_in_exact_silence_without_a_jump() {
    let wave = pcm16(24_000.0, 0, &[16_384; 64]);
    let mut player = start(&held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
    render(&mut player, SETTLED);
    player.apply(AudioCommand::SetMasterVolume(MasterVolume::MUTE));
    let left = channel(&render(&mut player, 960), 0);
    let largest = left
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max);
    assert!(left[0] > 0.24);
    assert!(largest <= left[0] / 479.0 * 1.001, "{largest}");
    assert!(left[480..].iter().all(|s| s.to_bits() == 0));
}
