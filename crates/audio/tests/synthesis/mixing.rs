use playdqmj1_audio::{AudioCommand, AudioQuality, MasterVolume};
use playdqmj1_core::nds::digest::sha256;

use crate::archive::{Patch, Wave};
use crate::{
    ADPCM, BASE_KEY, NOISE_KIND, PCM8, PCM16, PSG_KIND, SAMPLE_RATE, WAVE_KIND, held_note, patch,
    render, start,
};

const SETTLED: usize = 4_096;
const RHYTHM_AT: u8 = 37;
const CALL_AT: u8 = 52;

fn pcm16(sample_rate: u16, loop_start: u16, samples: &[i16]) -> Wave {
    Wave {
        encoding: PCM16,
        loops: true,
        sample_rate,
        timer: 0,
        loop_start,
        data: samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
    }
}

fn channel(pcm: &[f32], side: usize) -> Vec<f32> {
    pcm.iter().skip(side).step_by(2).copied().collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |max, s| max.max(s.abs()))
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

fn one_second(kind: u8, note: u8) -> Vec<f32> {
    let wave = pcm16(24_000, 0, &square(32));
    let mut player = start(&held_note(note), &[patch(kind)], &[wave]);
    render(&mut player, SETTLED);
    channel(&render(&mut player, SAMPLE_RATE as usize), 0)
}

#[test]
fn a_centred_note_reaches_both_sides_at_its_expected_level() {
    let wave = pcm16(24_000, 0, &[16_384; 64]);
    let bytecode = [&[0xC1, 127][..], &held_note(BASE_KEY)].concat();
    let mut player = start(&bytecode, &[patch(WAVE_KIND)], &[wave]);
    render(&mut player, SETTLED);
    let pcm = render(&mut player, 256);
    for side in [0, 1] {
        for level in channel(&pcm, side) {
            assert!((level - 0.113).abs() < 0.002, "side {side}: {level}");
        }
    }
}

#[test]
fn the_pan_sends_the_note_to_its_own_side() {
    for (pan, loud, silent) in [(0, 0, 1), (127, 1, 0)] {
        let mut sided = patch(WAVE_KIND);
        sided.pan = pan;
        let bytecode = [&[0xC0, pan][..], &held_note(BASE_KEY)].concat();
        let wave = pcm16(24_000, 0, &square(32));
        let mut player = start(&bytecode, &[sided], &[wave]);
        let pcm = render(&mut player, SETTLED * 2);
        assert!(peak(&channel(&pcm, loud)) > 0.1);
        assert!(peak(&channel(&pcm, silent)) < 1e-4);
    }
}

#[test]
fn a_note_sounds_at_the_pitch_of_its_key() {
    for (kind, note, hertz) in [
        (WAVE_KIND, BASE_KEY - 12, 187),
        (WAVE_KIND, BASE_KEY, 375),
        (WAVE_KIND, BASE_KEY + 12, 750),
        (PSG_KIND, 69, 440),
        (PSG_KIND, 81, 880),
    ] {
        let edges = rising_edges(&one_second(kind, note));
        assert!(edges.abs_diff(hertz) <= 1, "note {note}: {edges} Hz");
    }
}

#[test]
fn a_looped_wave_restarts_at_its_loop_point() {
    let samples: Vec<i16> = (0..48).map(|i| 4_096 + i * 512).collect();
    let loop_start = 20;
    let wave = pcm16(48_000, 10, &samples);
    let mut player = start(&held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
    player.apply(AudioCommand::SetQuality(AudioQuality::Classic));
    render(&mut player, 499);
    let left = channel(&render(&mut player, 1_000), 0);
    let gain = left[999] / f32::from(samples[walked(999, samples.len(), loop_start)]);
    for (frame, level) in left.iter().enumerate().skip(400) {
        let source = samples[walked(frame, samples.len(), loop_start)];
        assert!((level - f32::from(source) * gain).abs() < 1e-6, "{frame}");
    }
}

const fn walked(frame: usize, len: usize, loop_start: usize) -> usize {
    if frame < len {
        frame
    } else {
        loop_start + (frame - len) % (len - loop_start)
    }
}

#[test]
fn noise_changes_sign_without_a_short_period() {
    let mut player = start(&held_note(BASE_KEY), &[patch(NOISE_KIND)], &[]);
    render(&mut player, SETTLED);
    let left = channel(&render(&mut player, SETTLED), 0);
    let edges = rising_edges(&left);
    assert!((SETTLED / 5..SETTLED / 3).contains(&edges), "{edges}");
}

#[test]
fn the_sound_does_not_depend_on_the_block_size() {
    let play = |frames: usize| -> Vec<u32> {
        let mut player = scene(AudioQuality::Ultra);
        let mut pcm = Vec::new();
        for block in 0..8_192 / frames {
            if block * frames == 4_096 {
                player.apply(AudioCommand::SetMasterVolume(MasterVolume::MUTE));
            }
            pcm.extend(render(&mut player, frames).iter().map(|s| s.to_bits()));
        }
        pcm
    };
    let whole = play(1_024);
    assert_eq!(whole.len(), 16_384);
    assert_eq!(play(128), whole);
    assert_eq!(play(1), whole);
}

#[test]
fn a_mute_during_play_ends_in_exact_silence_without_a_jump() {
    let wave = pcm16(24_000, 0, &[16_384; 64]);
    let mut player = start(&held_note(BASE_KEY), &[patch(WAVE_KIND)], &[wave]);
    render(&mut player, SETTLED);
    player.apply(AudioCommand::SetMasterVolume(MasterVolume::MUTE));
    let left = channel(&render(&mut player, 960), 0);
    let largest = left
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max);
    assert!(left[0] > 0.08);
    assert!(largest <= left[0] / 479.0 * 1.001, "{largest}");
    assert!(left[480..].iter().all(|s| s.to_bits() == 0));
}

fn scene_waves() -> Vec<Wave> {
    let adpcm: Vec<u8> = (0..200u8).map(|i| i.wrapping_mul(37) ^ (i >> 1)).collect();
    vec![
        Wave {
            encoding: ADPCM,
            loops: true,
            sample_rate: 16_000,
            timer: 0,
            loop_start: 9,
            data: [vec![0, 4, 30, 0], adpcm].concat(),
        },
        Wave {
            encoding: PCM8,
            loops: false,
            sample_rate: 11_025,
            timer: 0,
            loop_start: 0,
            data: (0..=255).collect(),
        },
        pcm16(22_050, 0, &square(25)),
    ]
}

fn scene(quality: AudioQuality) -> playdqmj1_audio::AudioPlayer {
    let on = |kind, wave, pan| Patch {
        kind,
        wave,
        pan,
        ..patch(kind)
    };
    let patches = [
        on(WAVE_KIND, 0, 20),
        on(WAVE_KIND, 1, 110),
        on(PSG_KIND, 3, 64),
        on(NOISE_KIND, 0, 90),
        on(WAVE_KIND, 2, 64),
    ];
    let melody = [
        0x93, 1, RHYTHM_AT, 0, 0, 0xE1, 180, 0, 0xCA, 40, 0xCD, 2, 0xCB, 18, 0xD4, 3, 64, 100, 12,
        0x80, 8, 0xC4, 40, 67, 90, 6, 0x80, 6, 0xC4, 0, 0xFC, 0x95, CALL_AT, 0, 0, 0xFF, 0xFF,
    ];
    let rhythm = [
        0x81, 3, 0xC1, 80, 60, 127, 2, 0x80, 4, 0x81, 1, 72, 110, 9, 0xFF,
    ];
    let call = [
        0x81, 2, 69, 120, 10, 0x80, 10, 0x81, 4, 0xC0, 10, 55, 127, 20, 0x80, 20, 0xFD,
    ];
    assert_eq!(melody.len(), usize::from(RHYTHM_AT));
    assert_eq!(melody.len() + rhythm.len(), usize::from(CALL_AT));
    let bytecode = [&melody[..], &rhythm, &call].concat();
    let mut player = start(&bytecode, &patches, &scene_waves());
    player.apply(AudioCommand::SetQuality(quality));
    player
}

#[test]
fn the_scene_keeps_its_fingerprint_in_every_quality() {
    for (quality, expected) in [
        (AudioQuality::Classic, 0xbffa_5773_216b_a566),
        (AudioQuality::High, 0x346e_7ef5_e12c_f194),
        (AudioQuality::Ultra, 0xbe35_84fc_5cf9_f3c9),
    ] {
        let mut player = scene(quality);
        let pcm = render(&mut player, 48_000);
        let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        let digest = sha256(&bytes)
            .first_chunk::<8>()
            .map(|b| u64::from_be_bytes(*b));
        let metrics = player.report().metrics;
        assert_eq!(
            metrics.map(|m| (m.missed_notes, m.missing_waves)),
            Some((0, 0))
        );
        assert_eq!(digest, Some(expected), "{quality:?}");
    }
}
