use std::sync::Arc;

use playdqmj1_audio::driver::Channel;
use playdqmj1_audio::driver::clock::{BUS_CLOCK_HZ, FRAME_CYCLES, TICK_CYCLES};
use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality, MasterVolume, PreparedSequence};

use crate::archive::{Place, Strm, pack, sbnk, sseq, swar};
use crate::mixing::pcm16;
use crate::streams::{held, on as stream_on, prepared};
use crate::{BASE_KEY, NOISE_KIND, PSG_KIND, QUALITIES, SAMPLE_RATE, WAVE_KIND, extract, patch};
use crate::{held_note, render};

const LOUD_PLAYERS: u8 = 4;
const BLOCK: usize = 128;
const BLOCKS_OF_A_SONG: usize = 150;
const DESCENT: usize = 96;
const RATES: [(u32, usize); 2] = [(SAMPLE_RATE, DESCENT), (44_100, 88)];
const VOLUME: MasterVolume = match MasterVolume::from_step(17) {
    Some(volume) => volume,
    None => unreachable!(),
};
const NOTES: [u8; 14] = [
    0xB8, 16, 0xFF, 0xFF, 0xA2, 0x81, 1, 60, 127, 96, 0x81, 2, 64, 100,
];
const REST: [u8; 9] = [48, 0x81, 0, 67, 127, 24, 0x80, 96, 0xFF];
const DRAWN_BEND: [u8; 6] = [0xA0, 0xC4, 0x80, 0xFF, 0x7F, 0];

fn song(player: u8, bytecode: &[u8]) -> Result<Arc<PreparedSequence>, String> {
    let ramp: Vec<i16> = (-32..32).map(|i| i * 1_000).collect();
    let voices = [WAVE_KIND, PSG_KIND, NOISE_KIND].map(patch);
    let files = [
        sseq(&[&[0xC7, 0], bytecode].concat()),
        sbnk(&voices.map(|voice| (voice.kind, voice.record()))),
        swar(&[pcm16(24_000.0, 0, &ramp)]),
    ];
    let place = Place {
        player,
        ..Place::default()
    };
    let sequence = extract(&pack(&files, place), 0).map_err(|e| e.to_string())?;
    Ok(Arc::new(sequence))
}

fn new_player(quality: AudioQuality) -> AudioPlayer {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::SetQuality(quality));
    player.apply(AudioCommand::SetMasterVolume(VOLUME));
    player
}

fn in_full_sound(
    before: AudioQuality,
    quality: AudioQuality,
    frames: usize,
) -> Result<AudioPlayer, String> {
    in_full_sound_at(SAMPLE_RATE, before, quality, frames)
}

fn in_full_sound_at(
    rate: u32,
    before: AudioQuality,
    quality: AudioQuality,
    frames: usize,
) -> Result<AudioPlayer, String> {
    let fading = [&[0xD3, 0][..], &NOTES, &REST[..6], &[0x80, 4, 0xFF]].concat();
    let looped = Strm {
        loops: true,
        ..held(&[120, -120], 600)
    };
    let mut player = AudioPlayer::new(rate);
    player.apply(AudioCommand::SetQuality(before));
    player.apply(AudioCommand::Play(song(0, &fading)?));
    for loud in 1..=LOUD_PLAYERS {
        player.apply(AudioCommand::Play(song(loud, &held_note(BASE_KEY + loud))?));
    }
    player.apply(AudioCommand::PlayStream(prepared(
        &looped,
        stream_on(0, 64),
    )?));
    render(&mut player, frames - BLOCK);
    player.apply(AudioCommand::SetQuality(quality));
    let heard = render(&mut player, BLOCK);
    assert!(heard.iter().any(|level| level.abs() > 0.1), "{quality:?}");
    let metrics = player.report().metrics;
    let sounding = metrics.map(|m| (m.active_channels, m.sequence_players));
    assert_eq!(sounding, Some((9, 0b1_1110)), "{quality:?} {frames}");
    Ok(player)
}

fn stopped_in_full_sound(
    before: AudioQuality,
    quality: AudioQuality,
    frames: usize,
) -> Result<AudioPlayer, String> {
    let mut player = in_full_sound(before, quality, frames)?;
    player.apply(AudioCommand::SetMasterVolume(VOLUME));
    player.apply(AudioCommand::StopAll);
    Ok(player)
}

type Shown = (bool, u32, u32, u8, Option<u16>);

fn registers(player: &AudioPlayer) -> Vec<Shown> {
    let channels = player.registers().channels().iter();
    let shown = channels.map(|c| {
        let wave = c.wave().map(|wave| wave.index);
        (c.is_busy(), c.mix(), c.period(), c.duty(), wave)
    });
    shown.collect()
}

fn played(player: &mut AudioPlayer) -> Vec<(Vec<Shown>, Vec<u32>)> {
    render(player, DESCENT);
    let blocks = (0..BLOCKS_OF_A_SONG).map(|_| {
        let pcm = render(player, BLOCK);
        let bits = pcm.into_iter().map(f32::to_bits).collect();
        (registers(player), bits)
    });
    blocks.collect()
}

#[test]
fn nothing_sounds_after_a_stop_of_everything() -> Result<(), String> {
    for quality in QUALITIES {
        for before in QUALITIES {
            let mut player = stopped_in_full_sound(before, quality, 9_600)?;
            let metrics = player.report().metrics;
            let playing =
                metrics.map(|m| (m.active_channels, m.sequence_players, m.stream_players));
            assert_eq!(playing, Some((0, 0, 0)), "{quality:?}");
            render(&mut player, DESCENT - 1);
            for sample in render(&mut player, 9_600) {
                assert_eq!(sample.to_bits(), 0, "{before:?} {quality:?}");
            }
        }
    }
    Ok(())
}

fn frames_of(pcm: &[f32]) -> &[[f32; 2]] {
    pcm.as_chunks().0
}

fn assert_descends(from: [f32; 2], under: &[[f32; 2]], heard: &[[f32; 2]], case: &str) {
    assert_descends_in(DESCENT, from, under, heard, case);
}

fn assert_descends_in(
    descent: usize,
    from: [f32; 2],
    under: &[[f32; 2]],
    heard: &[[f32; 2]],
    case: &str,
) {
    for (at, (heard, under)) in heard.iter().zip(under).enumerate() {
        let share = descent.saturating_sub(at + 1) as f32 / descent as f32;
        for side in 0..2 {
            let expected = (under[side] + from[side] * share).clamp(-1.0, 1.0);
            let error = (heard[side] - expected).abs();
            assert!(error < 1e-6, "{case} {at}: {} {expected}", heard[side]);
        }
    }
}

fn assert_a_stop_descends(
    (rate, descent): (u32, usize),
    quality: AudioQuality,
    volume: MasterVolume,
) -> Result<(), String> {
    let silence = vec![[0.0; 2]; descent * 2];
    let mut loudest = 0.0f32;
    for frames in (4_800..5_600).step_by(97) {
        let case = format!("{rate} {quality:?} {volume:?} {frames}");
        let mut player = in_full_sound_at(rate, quality, quality, frames)?;
        player.apply(AudioCommand::SetMasterVolume(volume));
        let last = |pcm: &[f32]| frames_of(pcm).last().copied().unwrap_or_default();
        let from = last(&render(&mut player, BLOCK));
        loudest = loudest.max(from[0].abs());
        player.apply(AudioCommand::StopAll);
        let begun = render(&mut player, descent / 3);
        assert_descends_in(descent, from, &silence, frames_of(&begun), &case);
        player.apply(AudioCommand::StopAll);
        let again = render(&mut player, descent * 2);
        assert_descends_in(descent, last(&begun), &silence, frames_of(&again), &case);
        let after = &again[(descent - 1) * 2..];
        assert!(after.iter().all(|level| level.to_bits() == 0), "{case}");
    }
    assert!(loudest > 0.1, "{rate} {quality:?} {volume:?}: {loudest}");
    Ok(())
}

#[test]
fn a_stop_of_everything_descends_from_the_last_frame_in_two_milliseconds() -> Result<(), String> {
    for rate in RATES {
        for quality in QUALITIES {
            for volume in [VOLUME, MasterVolume::FULL] {
                assert_a_stop_descends(rate, quality, volume)?;
            }
        }
    }
    Ok(())
}

#[test]
fn a_sound_that_starts_during_the_descent_is_added_to_it() -> Result<(), String> {
    const JUST_BEFORE_A_GAME_FRAME: usize = 9_620;
    let looped = Strm {
        loops: true,
        ..held(&[120, -120], 600)
    };
    let stream = prepared(&looped, stream_on(0, 64))?;
    for quality in QUALITIES {
        let mut new = AudioPlayer::new(SAMPLE_RATE);
        new.apply(AudioCommand::SetQuality(quality));
        render(&mut new, JUST_BEFORE_A_GAME_FRAME);
        let mut player = in_full_sound(quality, quality, JUST_BEFORE_A_GAME_FRAME - 1)?;
        let from = render(&mut player, 1);
        player.apply(AudioCommand::StopAll);
        let [under, heard] = [&mut new, &mut player].map(|player| {
            player.apply(AudioCommand::PlayStream(Arc::clone(&stream)));
            render(player, DESCENT * 2)
        });
        let is_heard = |pcm: &[f32]| pcm.iter().any(|level| level.abs() > 0.1);
        assert!(is_heard(&under[..DESCENT * 2 - 2]), "{quality:?}");
        let case = format!("{quality:?}");
        assert_descends(
            [from[0], from[1]],
            frames_of(&under),
            frames_of(&heard),
            &case,
        );
    }
    Ok(())
}

#[test]
fn a_stop_of_everything_keeps_the_variables_that_the_players_share() -> Result<(), String> {
    const SET: [u8; 5] = [0xB0, 16, 5, 0, 0xFF];
    let when_five = [&[0xB8, 16, 5, 0, 0xA2][..], &held_note(BASE_KEY)].concat();
    let mut player = new_player(AudioQuality::High);
    player.apply(AudioCommand::Play(song(0, &SET)?));
    render(&mut player, 1_600);
    player.apply(AudioCommand::StopAll);
    player.apply(AudioCommand::Play(song(0, &when_five)?));
    render(&mut player, 1_600);
    let voices = player.report().metrics.map(|m| m.active_channels);
    assert_eq!(voices, Some(1));
    Ok(())
}

#[test]
fn a_song_after_a_stop_of_everything_sounds_as_in_a_new_player() -> Result<(), String> {
    let plain = [&NOTES[..], &REST].concat();
    let drawn = [&DRAWN_BEND[..], &plain].concat();
    for (rank, quality) in QUALITIES.into_iter().enumerate() {
        for (frames, wait) in [(4_800, 0), (5_003, 1), (9_601, 700), (11_225, 0)] {
            for bytecode in [&plain, &drawn] {
                let mut new = new_player(quality);
                render(&mut new, frames);
                let before = QUALITIES[(rank + 1) % QUALITIES.len()];
                let mut stopped = stopped_in_full_sound(before, quality, frames)?;
                let [expected, found] = [&mut new, &mut stopped].map(|player| {
                    render(player, wait);
                    let song = song(0, bytecode).map(AudioCommand::Play);
                    song.map(|song| {
                        player.apply(song);
                        played(player)
                    })
                });
                let (expected, found) = (expected?, found?);
                let apart = expected
                    .iter()
                    .zip(&found)
                    .position(|(new, old)| new != old);
                assert_eq!(apart, None, "{quality:?} {frames} {wait}");
                assert!(expected.iter().any(|(shown, _)| shown.iter().any(|c| c.0)));
            }
        }
    }
    Ok(())
}

#[test]
fn a_setting_changed_after_a_stop_of_everything_is_heard_at_once() -> Result<(), String> {
    const FRAMES: usize = 9_601;
    let settings = [
        AudioCommand::SetQuality(AudioQuality::High),
        AudioCommand::SetMasterVolume(MasterVolume::from_step(9).unwrap_or_default()),
    ];
    let mut new = AudioPlayer::new(SAMPLE_RATE);
    for setting in &settings {
        new.apply(setting.clone());
    }
    render(&mut new, FRAMES);
    let mut stopped = stopped_in_full_sound(AudioQuality::Ultra, AudioQuality::Classic, FRAMES)?;
    for setting in settings {
        stopped.apply(setting);
    }
    let song = song(0, &[&NOTES[..], &REST].concat())?;
    let [expected, found] = [&mut new, &mut stopped].map(|player| {
        player.apply(AudioCommand::Play(Arc::clone(&song)));
        played(player)
    });
    let apart = expected
        .iter()
        .zip(&found)
        .position(|(new, old)| new != old);
    assert_eq!(apart, None);
    Ok(())
}

#[test]
fn a_stop_of_everything_hands_every_sound_back_and_frees_none() -> Result<(), String> {
    for quality in QUALITIES {
        let mut player = new_player(quality);
        let mut sounds = Vec::new();
        for rank in 0..3 {
            let sequence = song(rank, &held_note(BASE_KEY))?;
            sounds.push(Arc::downgrade(&sequence));
            player.apply(AudioCommand::Play(sequence));
        }
        let stream = prepared(&held(&[64], 9_000), stream_on(0, 64))?;
        let streams = Arc::downgrade(&stream);
        player.apply(AudioCommand::PlayStream(stream));
        render(&mut player, 4_096);
        let first = player.apply(AudioCommand::StopAll);
        assert!(first.is_some());
        assert!(sounds.iter().all(|sound| sound.strong_count() == 1));
        assert_eq!(streams.strong_count(), 1);
        let others = core::iter::from_fn(|| player.take_retired()).count();
        assert_eq!(others, 3, "{quality:?}");
    }
    Ok(())
}

#[test]
fn a_stop_of_everything_leaves_every_track_to_the_next_song() -> Result<(), String> {
    const TRACKS: u8 = 32;
    let mut player = new_player(AudioQuality::High);
    for round in 0..=TRACKS {
        player.apply(AudioCommand::Play(song(0, &held_note(BASE_KEY))?));
        render(&mut player, 1_600);
        let voices = player.report().metrics.map(|m| m.active_channels);
        assert_eq!(voices, Some(1), "{round}");
        player.apply(AudioCommand::StopAll);
    }
    Ok(())
}

#[test]
fn the_counters_of_a_player_go_on_after_a_stop_of_everything() -> Result<(), String> {
    let mut player = new_player(AudioQuality::Ultra);
    player.apply(AudioCommand::Play(song(0, &[0x94, 2, 0, 0])?));
    render(&mut player, 4_800);
    player.apply(AudioCommand::Play(song(1, &held_note(BASE_KEY))?));
    render(&mut player, 4_800);
    let starts = |player: &AudioPlayer| {
        let channels = player.registers().channels().iter();
        channels.map(Channel::starts).sum::<u32>()
    };
    let counted = |player: &AudioPlayer| {
        let report = player.report();
        let metrics = report.metrics.map(|m| (m.frames_rendered, m.source_bits));
        (report.rejected_commands, metrics, starts(player))
    };
    let before = counted(&player);
    assert_eq!((before.0, before.2), (1, 1));
    player.apply(AudioCommand::StopAll);
    assert_eq!(counted(&player), before);
    render(&mut player, 4_800);
    player.apply(AudioCommand::Play(song(1, &held_note(BASE_KEY))?));
    render(&mut player, 4_800);
    let after = counted(&player);
    assert_eq!((after.0, after.2), (1, 2));
    assert_eq!(after.1.map(|(frames, _)| frames), Some(19_200));
    Ok(())
}

#[test]
fn a_song_after_a_stop_of_everything_waits_for_the_next_game_frame_at_most() -> Result<(), String> {
    let cycles = u64::from(FRAME_CYCLES + TICK_CYCLES) * u64::from(SAMPLE_RATE);
    let longest_wait = cycles.div_ceil(u64::from(BUS_CLOCK_HZ)) as usize;
    let first = |player: &mut AudioPlayer| -> Result<usize, String> {
        player.apply(AudioCommand::Play(song(0, &held_note(BASE_KEY))?));
        let pcm = render(player, 4_800);
        let mut frames = pcm.as_chunks::<2>().0.iter().enumerate().skip(DESCENT);
        let sound = frames.find(|(_, frame)| frame[0] != 0.0);
        sound
            .map(|(at, _)| at)
            .ok_or_else(|| String::from("no sound"))
    };
    let new = first(&mut new_player(AudioQuality::High))?;
    let mut waits = Vec::new();
    for frames in (4_800..8_400).step_by(37) {
        let mut player = stopped_in_full_sound(AudioQuality::Ultra, AudioQuality::High, frames)?;
        waits.push(first(&mut player)?);
    }
    let bounds = new..=new + longest_wait;
    let is_bounded = waits.iter().all(|wait| bounds.contains(wait));
    assert!(is_bounded, "{bounds:?}: {waits:?}");
    Ok(())
}
