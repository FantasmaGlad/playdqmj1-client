use playdqmj1_audio::{AudioRates, MasterVolume, PlayerReport};

use crate::archive::Wave;
use crate::{
    ADPCM, BASE_KEY, NOISE_KIND, PCM8, PCM16, PSG_KIND, SAMPLE_RATE, WAVE_KIND, held_note, patch,
    render, start,
};

const PCM_FLOAT_STEREO: u64 = 48_000 * 2 * 32;

fn looped(encoding: u8, bytes: usize) -> Wave {
    Wave {
        encoding,
        loops: true,
        sample_rate: 24_000,
        timer: 0,
        loop_start: 1,
        data: vec![0; bytes],
    }
}

fn rates(kind: u8, note: u8, wave: Wave) -> Option<AudioRates> {
    let mut player = start(&held_note(note), &[patch(kind)], &[wave]);
    render(&mut player, 4_096);
    let earlier = player.report();
    render(&mut player, 48_000);
    player.report().rates_since(&earlier)
}

#[test]
fn source_rate_counts_the_wave_bits_the_voices_walk() {
    let expected = |source| {
        Some(AudioRates {
            output_bits_per_second: PCM_FLOAT_STEREO,
            source_bits_per_second: source,
        })
    };
    let adpcm = || looped(ADPCM, 4 + 64);
    assert_eq!(rates(WAVE_KIND, BASE_KEY, adpcm()), expected(96_000));
    assert_eq!(rates(WAVE_KIND, BASE_KEY + 12, adpcm()), expected(192_000));
    assert_eq!(
        rates(WAVE_KIND, BASE_KEY, looped(PCM8, 64)),
        expected(192_000)
    );
    assert_eq!(
        rates(WAVE_KIND, BASE_KEY, looped(PCM16, 64)),
        expected(384_000)
    );
    assert_eq!(rates(PSG_KIND, BASE_KEY, adpcm()), expected(0));
    assert_eq!(rates(NOISE_KIND, BASE_KEY, adpcm()), expected(0));
}

#[test]
fn a_wave_that_ends_counts_each_of_its_samples_once() {
    let wave = Wave {
        loops: false,
        ..looped(ADPCM, 4 + 52)
    };
    let mut player = start(&held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
    render(&mut player, 48_000);
    let metrics = player.report().metrics;
    assert_eq!(metrics.map(|m| m.source_bits), Some(104 * 4));
    assert_eq!(metrics.map(|m| m.frames_rendered), Some(48_000));
    assert_eq!(metrics.map(|m| m.active_channels), Some(0));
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
    if let Some(metrics) = report.metrics.as_mut() {
        metrics.frames_rendered = (3 << 32) | 5;
        metrics.source_bits = u64::MAX;
    }
    let words = report.to_words();
    assert_eq!(PlayerReport::from_words(&words), Some(report));
    let mut invalid = words;
    invalid[15] = 21;
    assert_eq!(PlayerReport::from_words(&invalid), None);
}
