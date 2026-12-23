use std::sync::Arc;

use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality, MasterVolume, PreparedStream};

use crate::archive::{Place, Strm};
use crate::mixing::{channel, peak};
use crate::requests::{note_on, on};
use crate::spectrum::largest_step;
use crate::streams::{held, on as stream_on, prepared};
use crate::{BASE_KEY, QUALITIES, SAMPLE_RATE, held_note, render};

const SETTLED: usize = 4_096;
const TWELFTH_VOICE: u16 = 1 << 12;

const STOP: AudioCommand = AudioCommand::StopStream {
    player: 0,
    frames: 0,
};

fn endless() -> Result<Arc<PreparedStream>, String> {
    let looped = Strm {
        loops: true,
        ..held(&[96, 32], 600)
    };
    prepared(&looped, stream_on(0, 64))
}

fn player_of(quality: AudioQuality) -> AudioPlayer {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::SetQuality(quality));
    player
}

#[test]
fn a_track_forgets_the_voice_that_a_stream_took() -> Result<(), String> {
    const ONE_SECOND: [u8; 3] = [0x80, 96, 0xFF];
    let on_one_voice = |player| Place {
        voices: TWELFTH_VOICE,
        ..on(player, 64)
    };
    let first = [&[0xC7, 0, BASE_KEY, 127, 0xFF, 0x7F][..], &ONE_SECOND].concat();
    let mut player = player_of(AudioQuality::High);
    player.apply(AudioCommand::Play(note_on(on_one_voice(0), &first)?));
    render(&mut player, 9_600);
    player.apply(AudioCommand::PlayStream(endless()?));
    render(&mut player, 4_800);
    player.apply(STOP);
    let second = note_on(on_one_voice(1), &held_note(BASE_KEY))?;
    player.apply(AudioCommand::Play(second));
    let level = |player: &mut AudioPlayer, frames| peak(&render(player, frames)[frames..]);
    let before = level(&mut player, 9_600);
    assert!((before - 0.375).abs() < 1e-4, "{before}");
    let after = level(&mut player, 96_000);
    assert!((after - 0.375).abs() < 1e-4, "{after}");
    let playing = player.report().metrics;
    assert_eq!(
        playing.map(|m| (m.sequence_players, m.active_channels)),
        Some((2, 1))
    );
    Ok(())
}

#[test]
fn a_stream_is_handed_back_only_once_nothing_reads_it() -> Result<(), String> {
    for quality in QUALITIES {
        let stopped = |hands_back: bool| -> Result<Vec<u32>, String> {
            let mut player = player_of(quality);
            player.apply(AudioCommand::PlayStream(endless()?));
            render(&mut player, SETTLED);
            player.apply(STOP);
            let (mut handed_back, mut pcm) = (0, Vec::new());
            for _ in 0..1_024 {
                if hands_back {
                    handed_back += usize::from(player.take_retired().is_some());
                }
                pcm.extend(render(&mut player, 1));
            }
            assert_eq!(handed_back, usize::from(hands_back), "{quality:?}");
            assert!(peak(&channel(&pcm, 0)) > 0.3, "{quality:?}");
            assert!(peak(&channel(&pcm, 1)) > 0.1, "{quality:?}");
            Ok(pcm.into_iter().map(f32::to_bits).collect())
        };
        assert_eq!(stopped(true)?, stopped(false)?, "{quality:?}");
    }
    Ok(())
}

#[test]
fn a_cut_left_unfinished_by_a_change_of_quality_is_not_heard_when_it_returns() -> Result<(), String>
{
    for shift in (0..250).step_by(24) {
        let mut player = player_of(AudioQuality::Ultra);
        player.apply(AudioCommand::PlayStream(endless()?));
        render(&mut player, SETTLED + shift);
        player.apply(AudioCommand::SetQuality(AudioQuality::High));
        assert!(peak(&render(&mut player, 300)) > 0.3);
        player.apply(STOP);
        render(&mut player, SETTLED);
        player.apply(AudioCommand::SetQuality(AudioQuality::Ultra));
        let silence = render(&mut player, SETTLED);
        assert!(silence.iter().all(|level| *level == 0.0), "{shift}");
    }
    Ok(())
}

#[test]
fn a_stop_of_everything_starts_the_counts_of_the_voices_again() -> Result<(), String> {
    let priority = |value| [0xC6, value, BASE_KEY, 127, 0xFF, 0x7F];
    let notes = [priority(20), priority(10), priority(30)].concat();
    let bytecode = [&[0xC7, 0][..], &notes, &held_note(BASE_KEY)[4..]].concat();
    let place = Place {
        voices: TWELFTH_VOICE,
        ..on(0, 64)
    };
    let mut player = player_of(AudioQuality::Ultra);
    let counts = |player: &AudioPlayer| {
        let metrics = player.report().metrics;
        metrics.map(|m| (m.lost_notes, m.stolen_voices))
    };
    player.apply(AudioCommand::Play(note_on(place, &bytecode)?));
    render(&mut player, SETTLED);
    assert_eq!(counts(&player), Some((1, 1)));
    player.apply(AudioCommand::StopAll);
    assert_eq!(counts(&player), Some((0, 0)));
    Ok(())
}

#[test]
fn a_mute_over_a_stream_alone_ends_without_a_jump() -> Result<(), String> {
    let mut player = player_of(AudioQuality::High);
    player.apply(AudioCommand::PlayStream(endless()?));
    render(&mut player, SETTLED);
    player.apply(AudioCommand::SetMasterVolume(MasterVolume::MUTE));
    let pcm = render(&mut player, 960);
    for (side, level) in [(0, 0.75), (1, 0.25)] {
        let samples = channel(&pcm, side);
        let step = largest_step(&samples);
        assert!((samples[0] - level).abs() < level / 100.0, "{}", samples[0]);
        assert!(step <= level / 479.0, "{side}: {step}");
        assert!(samples[480..].iter().all(|s| s.to_bits() == 0));
    }
    Ok(())
}
