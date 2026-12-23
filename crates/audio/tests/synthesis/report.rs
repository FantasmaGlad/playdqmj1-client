use playdqmj1_audio::driver::Format;
use playdqmj1_audio::{
    AudioCommand, AudioPlayer, AudioQuality, AudioRates, MasterVolume, PlayerReport,
};

use crate::archive::Wave;
use crate::{
    ADPCM, BASE_KEY, NOISE_KIND, PCM8, PCM16, PSG_KIND, QUALITIES, SAMPLE_RATE, WAVE_KIND,
    held_note, patch, player_of, render, start,
};

const PCM_FLOAT_STEREO: u64 = 48_000 * 2 * 32;

fn looped(encoding: u8, bytes: usize) -> Wave {
    Wave {
        encoding,
        loops: true,
        timer: 698,
        loop_start: 1,
        data: vec![0; bytes],
    }
}

fn rates(quality: AudioQuality, kind: u8, note: u8, wave: Wave) -> Option<AudioRates> {
    let mut player = player_of(quality, &held_note(note), &[patch(kind)], &[wave]);
    render(&mut player, 4_096);
    let earlier = player.report();
    render(&mut player, 48_000);
    player.report().rates_since(&earlier)
}

#[test]
fn source_rate_counts_the_wave_bits_the_voices_walk() {
    let adpcm = || looped(ADPCM, 4 + 64);
    for (kind, note, wave, bits, timer) in [
        (WAVE_KIND, BASE_KEY, adpcm(), 4, 698),
        (WAVE_KIND, BASE_KEY + 12, adpcm(), 4, 349),
        (WAVE_KIND, BASE_KEY, looped(PCM8, 64), 8, 698),
        (WAVE_KIND, BASE_KEY, looped(PCM16, 64), 16, 698),
        (PSG_KIND, BASE_KEY, adpcm(), 0, 698),
        (NOISE_KIND, BASE_KEY, adpcm(), 0, 698),
    ] {
        for quality in QUALITIES {
            let expected = 16_756_991 / timer * bits;
            let Some(rates) = rates(quality, kind, note, wave.clone()) else {
                unreachable!("the output made progress");
            };
            assert_eq!(rates.output_bits_per_second, PCM_FLOAT_STEREO);
            let error = rates.source_bits_per_second.abs_diff(expected);
            assert!(error <= bits, "{quality:?} {kind} {note}: {error}");
        }
    }
}

#[test]
fn a_wave_that_ends_counts_each_of_its_samples_once() {
    let wave = Wave {
        loops: false,
        ..looped(ADPCM, 4 + 52)
    };
    for quality in QUALITIES {
        let waves = [wave.clone()];
        let mut player = player_of(quality, &held_note(BASE_KEY), &[patch(WAVE_KIND)], &waves);
        render(&mut player, 48_000);
        let metrics = player.report().metrics;
        assert_eq!(metrics.map(|m| m.source_bits), Some(104 * 4));
        assert_eq!(metrics.map(|m| m.frames_rendered), Some(48_000));
        assert_eq!(metrics.map(|m| m.active_channels), Some(0));
    }
}

#[test]
fn a_note_without_its_wave_is_counted() {
    let mut absent = patch(WAVE_KIND);
    absent.wave = 9;
    let mut player = start(&held_note(BASE_KEY), &[absent], &[looped(ADPCM, 68)]);
    render(&mut player, 4_096);
    let metrics = player.report().metrics;
    assert_eq!(metrics.map(|m| m.missing_waves), Some(1));
    assert_eq!(metrics.map(|m| m.missed_notes), Some(0));
    assert_eq!(metrics.map(|m| m.active_channels), Some(0));
    player.apply(AudioCommand::StopAll);
    let metrics = player.report().metrics;
    assert_eq!(metrics.map(|m| m.missing_waves), Some(0));
}

fn voices_after(bytecode: &[u8]) -> Option<(usize, u32)> {
    let mut absent = patch(WAVE_KIND);
    absent.wave = 9;
    let patches = [absent, patch(PSG_KIND)];
    let mut player = start(bytecode, &patches, &[looped(ADPCM, 68)]);
    render(&mut player, 4_096);
    let metrics = player.report().metrics;
    metrics.map(|m| (m.active_channels, m.missing_waves))
}

#[test]
fn a_draw_keeps_the_sign_of_its_limit() {
    const ABOVE_ZERO: u8 = 0xBA;
    const BELOW_ZERO: u8 = 0xBC;
    for (limit, comparison, voices) in [
        (100i16, ABOVE_ZERO, 1),
        (100, BELOW_ZERO, 0),
        (-100, ABOVE_ZERO, 0),
        (-100, BELOW_ZERO, 1),
    ] {
        let [low, high] = limit.to_le_bytes();
        let draw = [0x81, 1, 0xB6, 0, low, high, comparison, 0, 0, 0, 0xA2];
        let bytecode = [&draw[..], &held_note(BASE_KEY)].concat();
        assert_eq!(voices_after(&bytecode), Some((voices, 0)), "{limit}");
    }
}

#[test]
fn a_program_above_the_largest_one_changes_nothing() {
    let above = [0x81, 1, 0x81, 0x84, 0x80, 0];
    let bytecode = [&above[..], &held_note(BASE_KEY)].concat();
    assert_eq!(voices_after(&bytecode), Some((1, 0)));
}

#[test]
fn rates_need_progress_from_the_same_output() {
    let mut player = start(
        &held_note(BASE_KEY),
        &[patch(WAVE_KIND)],
        &[looped(ADPCM, 68)],
    );
    let earlier = player.report();
    assert_eq!(player.report().rates_since(&earlier), None);
    render(&mut player, 64);
    let later = player.report();
    assert!(later.rates_since(&earlier).is_some());
    assert_eq!(earlier.rates_since(&later), None);
    assert_eq!(later.rates_since(&PlayerReport::default()), None);
    let mut other = later;
    if let Some(metrics) = other.metrics.as_mut() {
        metrics.sample_rate = SAMPLE_RATE / 2;
    }
    assert_eq!(other.rates_since(&earlier), None);
}

#[test]
fn report_words_carry_wide_counters_and_the_volume() {
    let mut player = start(
        &held_note(BASE_KEY),
        &[patch(WAVE_KIND)],
        &[looped(ADPCM, 68)],
    );
    render(&mut player, 1_024);
    let mut report = player.report();
    report.master_volume = MasterVolume::from_step(7);
    report.applied_commands = 14;
    if let Some(metrics) = report.metrics.as_mut() {
        metrics.frames_rendered = (3 << 32) | 5;
        metrics.source_bits = u64::MAX;
        metrics.lost_notes = 11;
        metrics.stolen_voices = 12;
        assert_eq!(metrics.sequence_players, 1);
        metrics.sequence_players = 0x8000_0009;
        assert_eq!(metrics.stream_players, 0);
        metrics.stream_players = 13;
        metrics.sequence_priorities = core::array::from_fn(|player| player as u8);
        metrics.stream_priorities = [40, 41, 42, 43];
    }
    let words = report.to_words();
    assert_eq!(words[25..30], [11, 12, 0x8000_0009, 13, 14]);
    assert_eq!((words[30], words[37]), (0x0302_0100, 0x1F1E_1D1C));
    assert_eq!(words[38..], [0x2B2A_2928]);
    assert_eq!(PlayerReport::from_words(&words), Some(report));
    let mut invalid = words;
    invalid[15] = 21;
    assert_eq!(PlayerReport::from_words(&invalid), None);
}

#[test]
fn the_registers_show_the_voice_of_a_note() {
    let mut player = start(&held_note(BASE_KEY), &[patch(PSG_KIND)], &[]);
    let voices = |player: &AudioPlayer| {
        let channels = player.registers().channels().iter();
        let busy = channels.filter(|channel| channel.is_busy());
        busy.map(|channel| (channel.format(), channel.duty(), channel.volume()))
            .collect::<Vec<_>>()
    };
    assert_eq!(voices(&player), []);
    render(&mut player, 4_800);
    assert_eq!(voices(&player), [(Format::Generator, 0, 127)]);
    player.apply(AudioCommand::StopAll);
    render(&mut player, 48_000);
    assert_eq!(voices(&player), []);
}
