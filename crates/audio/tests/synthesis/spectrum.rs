use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use playdqmj1_audio::driver::pitch::period;
use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality};

use crate::archive::{Place, Wave, pack, sbnk, sseq, swar};
use crate::mixing::{channel, pcm16};
use crate::{BASE_KEY, CHANNEL_CLOCK_HZ, PSG_KIND, QUALITIES, SAMPLE_RATE, WAVE_KIND, held_note};
use crate::{extract, patch, player_of, render, timer_of};

const FRAMES: usize = 16_384;
const OUTPUT_HZ: f64 = 48_000.0;

fn window(at: usize) -> f64 {
    let angle = TAU * at as f64 / FRAMES as f64;
    0.358_75 - 0.488_29 * angle.cos() + 0.141_28 * (2.0 * angle).cos()
        - 0.011_68 * (3.0 * angle).cos()
}

struct Spectrum {
    signal: Vec<f64>,
    weight: f64,
    energy: f64,
}

impl Spectrum {
    fn of(pcm: &[f32]) -> Self {
        let signal: Vec<f64> = pcm.iter().copied().map(f64::from).collect();
        let weight = (0..signal.len()).map(window).sum();
        let mut spectrum = Self {
            signal,
            weight,
            energy: 0.0,
        };
        spectrum.energy = spectrum.left();
        spectrum
    }

    fn left(&self) -> f64 {
        let weighted = self.signal.iter().enumerate();
        weighted
            .map(|(at, value)| (value * window(at)).powi(2))
            .sum()
    }

    fn remove(&mut self, hertz: f64) -> f64 {
        let step = TAU * hertz / OUTPUT_HZ;
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (at, value) in self.signal.iter().enumerate() {
            let (sine, cosine) = (step * at as f64).sin_cos();
            real += value * window(at) * cosine;
            imaginary += value * window(at) * sine;
        }
        let share = if hertz == 0.0 { 1.0 } else { 2.0 } / self.weight;
        for (at, value) in self.signal.iter_mut().enumerate() {
            let (sine, cosine) = (step * at as f64).sin_cos();
            *value -= share * (real * cosine + imaginary * sine);
        }
        share * real.hypot(imaginary)
    }

    fn residue_db(&self) -> f64 {
        10.0 * (self.left() / self.energy).log10()
    }
}

fn sine(period: usize, periods: usize, amplitude: f64) -> Vec<i16> {
    let angle = |at: usize| TAU * at as f64 / period as f64;
    (0..period * periods)
        .map(|at| (amplitude * angle(at).sin()).round() as i16)
        .collect()
}

fn settled(quality: AudioQuality, kind: u8, wave: u16, note: u8, waves: &[Wave]) -> Vec<f32> {
    let mut voice = patch(kind);
    voice.wave = wave;
    let mut player = player_of(quality, &held_note(note), &[voice], waves);
    render(&mut player, 4_096);
    channel(&render(&mut player, FRAMES), 0)
}

fn tone(quality: AudioQuality, period: usize, wave_hz: f64) -> (f64, f64) {
    let wave = pcm16(wave_hz, 0, &sine(period, 128 / period, 29_000.0));
    let hertz = CHANNEL_CLOCK_HZ / f64::from(timer_of(wave_hz)) / period as f64;
    let mut spectrum = Spectrum::of(&settled(quality, WAVE_KIND, 0, BASE_KEY, &[wave]));
    let level = spectrum.remove(hertz);
    spectrum.remove(0.0);
    (level / (29_000.0 / 65_536.0), spectrum.residue_db())
}

fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

#[test]
fn a_tone_keeps_its_level_and_loses_its_images_as_the_quality_rises() {
    for (period, wave_hz) in [
        (32, 11_025.0),
        (32, 22_050.0),
        (8, 11_025.0),
        (8, 22_050.0),
        (4, 22_050.0),
        (4, 32_000.0),
        (16, 60_000.0),
        (8, 76_000.0),
    ] {
        let [classic, high, ultra] = QUALITIES.map(|quality| {
            let (level, residue) = tone(quality, period, wave_hz);
            (decibels(level), residue)
        });
        let name = format!("{period} samples at {wave_hz} Hz");
        assert!(classic.0.abs() < 0.9, "{name}: {classic:?}");
        assert!(high.0.abs() < 0.6, "{name}: {high:?}");
        assert!(ultra.0.abs() < 0.01, "{name}: {ultra:?}");
        assert!(high.1 < classic.1 - 13.0, "{name}: {high:?} {classic:?}");
        assert!(ultra.1 < -75.0, "{name}: {ultra:?}");
    }
}

#[test]
fn a_tone_above_half_the_output_rate_does_not_fold_back_in_ultra() {
    for (period, wave_hz) in [
        (3, 90_000.0),
        (4, 120_000.0),
        (5, 140_000.0),
        (6, 180_000.0),
    ] {
        let [high, ultra] = [AudioQuality::High, AudioQuality::Ultra].map(|quality| {
            let wave = pcm16(wave_hz, 0, &sine(period, 60 / period * 2, 29_000.0));
            let left = settled(quality, WAVE_KIND, 0, BASE_KEY, &[wave]);
            let energy: f64 = left.iter().map(|v| f64::from(*v).powi(2)).sum();
            decibels((energy / left.len() as f64 * 2.0).sqrt() / (29_000.0 / 65_536.0))
        });
        assert!(high > -2.0, "{wave_hz}: {high}");
        assert!(ultra < -65.0, "{wave_hz}: {ultra}");
    }
}

#[test]
fn a_square_keeps_its_harmonics_and_loses_its_aliases() {
    for note in [60u8, 72, 84, 96, 108] {
        let timer = period(8_006, (i32::from(note) - 60) * 64) & 0xFFFC;
        let hertz = CHANNEL_CLOCK_HZ / f64::from(timer) / 8.0;
        let [classic, high, ultra] = QUALITIES.map(|quality| {
            let mut spectrum = Spectrum::of(&settled(quality, PSG_KIND, 3, note, &[]));
            let first = decibels(spectrum.remove(hertz) * PI / 2.0);
            for harmonic in 2..=(OUTPUT_HZ / 2.0 / hertz) as usize {
                spectrum.remove(hertz * harmonic as f64);
            }
            (first, spectrum.residue_db())
        });
        assert!(
            classic.0.abs() < 0.02 && classic.1 > -26.0,
            "{note}: {classic:?}"
        );
        for (first, residue) in [high, ultra] {
            assert!(first.abs() < 0.12, "{note}: {first}");
            assert!(residue < -62.0, "{note}: {residue}");
        }
    }
}

#[test]
fn a_mix_louder_than_full_scale_is_bent_in_high_and_held_back_in_ultra() {
    let wave_hz = 11_025.0;
    let hertz = CHANNEL_CLOCK_HZ / f64::from(timer_of(wave_hz)) / 32.0;
    let chord = [BASE_KEY, 127, 0xFF, 0x7F].repeat(8);
    let bytecode = [&[0xC7, 0][..], &chord, &[0x80, 0xFF, 0x7F, 0xFF]].concat();
    let [(clipped, _), (bent, _), (held, residue)] = QUALITIES.map(|quality| {
        let wave = pcm16(wave_hz, 0, &sine(32, 4, 29_000.0));
        let mut player = player_of(quality, &bytecode, &[patch(WAVE_KIND)], &[wave]);
        render(&mut player, 48_000);
        let left = channel(&render(&mut player, FRAMES), 0);
        let mut spectrum = Spectrum::of(&left);
        spectrum.remove(hertz);
        let peak = left
            .iter()
            .fold(0.0f32, |peak, level| peak.max(level.abs()));
        (peak, spectrum.residue_db())
    });
    assert!((clipped - 1.0).abs() < f32::EPSILON, "{clipped}");
    assert!((0.99..1.0).contains(&bent), "{bent}");
    assert!((0.95..=0.981).contains(&held), "{held}");
    assert!(residue < -35.0, "{residue}");
}

#[test]
fn a_quality_resumes_a_wave_where_the_other_left_it() {
    const COMPARED_FROM: usize = 9_000;
    let wave_hz = 11_025.0;
    let playing = |quality| {
        let wave = pcm16(wave_hz, 0, &sine(32, 4, 29_000.0));
        player_of(quality, &held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave])
    };
    for steady in QUALITIES {
        let mut player = playing(steady);
        render(&mut player, COMPARED_FROM);
        let expected = render(&mut player, 4_096);
        for other in QUALITIES {
            let mut player = playing(steady);
            let mut rendered = 0;
            for (at, quality) in [(3_001, other), (5_555, steady)] {
                for _ in rendered..at {
                    render(&mut player, 1);
                }
                rendered = at;
                player.apply(AudioCommand::SetQuality(quality));
            }
            render(&mut player, COMPARED_FROM - rendered);
            let resumed = render(&mut player, 4_096);
            let pairs = resumed.iter().zip(&expected);
            let away = pairs.fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
            let allowed = match steady {
                AudioQuality::Classic => 0.0,
                AudioQuality::High | AudioQuality::Ultra => 1e-6,
            };
            assert!(away <= allowed, "{steady:?} by {other:?}: {away}");
        }
    }
}

pub fn largest_step(samples: &[f32]) -> f32 {
    let steps = samples.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

#[test]
fn a_change_of_quality_never_leaves_the_tone_further_than_the_qualities_do() {
    const SWITCH: usize = 6_000;
    let wave_hz = 11_025.0;
    let hertz = CHANNEL_CLOCK_HZ / f64::from(timer_of(wave_hz)) / 32.0;
    for first in QUALITIES {
        for second in QUALITIES {
            let wave = pcm16(wave_hz, 0, &sine(32, 4, 29_000.0));
            let mut player = player_of(first, &held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
            render(&mut player, 4_096);
            let mut pcm = channel(&render(&mut player, SWITCH), 0);
            player.apply(AudioCommand::SetQuality(second));
            pcm.extend(channel(&render(&mut player, FRAMES - SWITCH), 0));
            let mut spectrum = Spectrum::of(&pcm);
            spectrum.remove(hertz);
            let away = |from: usize, to: usize| {
                let left = spectrum.signal[from..to].iter();
                left.fold(0.0f64, |most, value| most.max(value.abs()))
            };
            let steady = away(2_000, SWITCH).max(away(SWITCH + 2_000, FRAMES - 2_000));
            let during = away(SWITCH, SWITCH + 2_000);
            assert!(
                during <= steady * 1.01,
                "{first:?} {second:?}: {during} {steady}"
            );
            if ![first, second].contains(&AudioQuality::Classic) {
                assert!(during < 2e-4, "{first:?} {second:?}: {during}");
            }
        }
    }
}

#[test]
fn ultra_spreads_a_change_of_volume_over_a_tick() {
    let quieter = [
        0xC7, 0, 60, 127, 0xFF, 0x7F, 0x80, 60, 0xC1, 64, 0x80, 60, 0xFF,
    ];
    let steps = |quality| {
        let wave = pcm16(24_000.0, 0, &[29_000; 64]);
        let mut player = player_of(quality, &quieter, &[patch(WAVE_KIND)], &[wave]);
        let left = channel(&render(&mut player, 48_000), 0);
        (left[20_000], largest_step(&left[4_096..]))
    };
    let (level, step) = steps(AudioQuality::High);
    assert!(step > level * 0.7, "{step}");
    let (level, step) = steps(AudioQuality::Ultra);
    assert!(step < level * 0.75 / 249.0, "{step}");
}

#[test]
fn ultra_spreads_a_stolen_voice_over_two_milliseconds() -> Result<(), String> {
    let stolen = [
        0xC7, 0, 60, 127, 0xFF, 0x7F, 0x80, 60, 0x81, 1, 60, 127, 0xFF, 0x7F, 0x80, 0xFF, 0x7F,
        0xFF,
    ];
    let mut silence = patch(WAVE_KIND);
    silence.wave = 1;
    let files = [
        sseq(&stolen),
        sbnk(&[patch(WAVE_KIND), silence].map(|voice| (voice.kind, voice.record()))),
        swar(&[29_000, 0].map(|level| pcm16(24_000.0, 0, &[level; 64]))),
    ];
    let one_voice = Place {
        voices: 0x10,
        ..Place::default()
    };
    let sequence = extract(&pack(&files, one_voice), 0).map_err(|e| e.to_string())?;
    let sequence = Arc::new(sequence);
    let step = |quality| {
        let mut player = AudioPlayer::new(SAMPLE_RATE);
        player.apply(AudioCommand::SetQuality(quality));
        player.apply(AudioCommand::Play(Arc::clone(&sequence)));
        let left = channel(&render(&mut player, 48_000), 0);
        assert_eq!(left[47_999].to_bits(), 0);
        largest_step(&left[4_096..]) / left[20_000]
    };
    let cut = step(AudioQuality::High);
    assert!((0.99..=1.01).contains(&cut), "{cut}");
    let spread = step(AudioQuality::Ultra);
    assert!(spread > 0.0 && spread < 1.0 / 119.0, "{spread}");
    Ok(())
}
