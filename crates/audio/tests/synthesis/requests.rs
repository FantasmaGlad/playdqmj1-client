use std::sync::Arc;

use playdqmj1_audio::prepared::{SequenceParts, Summary};
use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality, PreparedSequence};

use crate::archive::{Patch, Place, pack, sbnk, sseq, swar};
use crate::game::Game;
use crate::mixing::pcm16;
use crate::{BASE_KEY, QUALITIES, SAMPLE_RATE, WAVE_KIND, extract, held_note, patch, render};

const REQUESTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/synthesis/requests");
#[test]
fn requests_of_the_game_write_the_registers_of_the_console() -> Result<(), String> {
    let mut played = 0;
    for entry in std::fs::read_dir(REQUESTS).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let steps = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let (trace, expected) = Game::run(&steps)?;
        assert_eq!(trace, expected, "{name}");
        played += 1;
    }
    assert_eq!(played, 9);
    Ok(())
}

pub fn note_on(place: Place, sequence: &[u8]) -> Result<Arc<PreparedSequence>, String> {
    let voice = Patch {
        pan: 96,
        ..patch(WAVE_KIND)
    };
    let waves = [pcm16(24_000.0, 0, &[16_384; 64])];
    let files = [
        sseq(sequence),
        sbnk(&[(voice.kind, voice.record())]),
        swar(&waves),
    ];
    let sequence = extract(&pack(&files, place), 0).map_err(|e| e.to_string())?;
    Ok(Arc::new(sequence))
}

pub fn on(player: u8, player_priority: u8) -> Place {
    Place {
        player_priority,
        player,
        ..Place::default()
    }
}

#[test]
fn every_sequence_is_handed_back_once_and_none_is_refused_for_want_of_room() -> Result<(), String> {
    for quality in QUALITIES {
        let mut output = AudioPlayer::new(SAMPLE_RATE);
        output.apply(AudioCommand::SetQuality(quality));
        let mut handed_back = 0;
        let mut requested = Vec::new();
        for request in 0..200u8 {
            let player = request.wrapping_mul(7) % 32;
            let sequence = note_on(on(player, 0), &held_note(40 + player))?;
            requested.push(Arc::clone(&sequence));
            handed_back += usize::from(output.apply(AudioCommand::Play(sequence)).is_some());
            render(&mut output, 300);
        }
        assert_eq!(output.report().rejected_commands, 0);
        let playing = output.report().metrics.map(|m| m.sequence_players);
        assert_eq!(playing.map(u32::count_ones), Some(16));
        handed_back += usize::from(output.apply(AudioCommand::StopAll).is_some());
        render(&mut output, 4_096);
        while output.take_retired().is_some() {
            handed_back += 1;
        }
        assert_eq!(handed_back, requested.len());
        assert!(
            requested
                .iter()
                .all(|sequence| Arc::strong_count(sequence) == 1)
        );
        assert!(render(&mut output, 256).iter().all(|v| *v == 0.0));
    }
    Ok(())
}

fn numbered(id: u16, player: u8, bytecode: &[u8]) -> Result<AudioCommand, String> {
    let parts = SequenceParts {
        summary: Summary {
            sequence_id: id,
            bank_id: id + 100,
            player,
            volume: 127,
            ..Summary::default()
        },
        bytecode,
        ..SequenceParts::default()
    };
    let sequence = PreparedSequence::encode(&parts).ok_or("the sequence is out of range")?;
    Ok(AudioCommand::Play(Arc::new(sequence)))
}

#[test]
fn the_report_names_the_newest_sequence_that_still_plays() -> Result<(), String> {
    const SHORT: &[u8] = &[0x80, 4, 0xFF];
    const LONG: &[u8] = &[0x80, 0xFF, 0x7F, 0xFF];
    let mut output = AudioPlayer::new(SAMPLE_RATE);
    let named = |output: &AudioPlayer| {
        let metrics = output.report().metrics;
        metrics.map(|m| (m.active_sseq_id, m.active_sbnk_id))
    };
    assert_eq!(named(&output), Some((None, None)));
    output.apply(numbered(8, 0, LONG)?);
    output.apply(numbered(9, 9, SHORT)?);
    assert_eq!(named(&output), Some((Some(9), Some(109))));
    render(&mut output, SAMPLE_RATE as usize);
    assert_eq!(named(&output), Some((Some(8), Some(108))));
    output.apply(AudioCommand::StopAll);
    assert_eq!(named(&output), Some((None, None)));
    output.apply(numbered(7, 0, SHORT)?);
    render(&mut output, SAMPLE_RATE as usize);
    assert_eq!(named(&output), Some((None, None)));
    Ok(())
}

#[test]
fn a_weaker_sequence_is_refused_handed_back_and_counted() -> Result<(), String> {
    let mut output = AudioPlayer::new(SAMPLE_RATE);
    let strong = note_on(on(3, 64), &held_note(BASE_KEY))?;
    let weak = note_on(on(3, 63), &held_note(BASE_KEY))?;
    assert_eq!(output.apply(AudioCommand::Play(strong)), None);
    let refused = output.apply(AudioCommand::Play(Arc::clone(&weak)));
    assert_eq!(refused, Some(weak));
    assert_eq!(output.report().rejected_commands, 1);
    Ok(())
}

#[test]
fn a_music_and_an_effect_sound_together_and_stop_apart() -> Result<(), String> {
    let mut output = AudioPlayer::new(SAMPLE_RATE);
    output.apply(AudioCommand::SetQuality(AudioQuality::High));
    let level = |output: &mut AudioPlayer| -> [f32; 2] {
        let pcm = render(output, 1_600);
        [pcm[3_198], pcm[3_199]]
    };
    let assert_near = |level: [f32; 2], expected: [f32; 2]| {
        let mut pairs = level.iter().zip(expected);
        let near = pairs.all(|(level, expected)| (level - expected).abs() < 1e-4);
        assert!(near, "{level:?} {expected:?}");
    };
    output.apply(AudioCommand::Play(note_on(
        on(0, 64),
        &held_note(BASE_KEY),
    )?));
    let alone = {
        level(&mut output);
        level(&mut output)
    };
    assert_near(alone, [0.125, 0.375]);
    output.apply(AudioCommand::Play(note_on(on(3, 0), &held_note(BASE_KEY))?));
    let together = {
        level(&mut output);
        level(&mut output)
    };
    assert_near(together, [0.25, 0.75]);
    let quieter = AudioCommand::Fade {
        player: 0,
        volume: 0,
        frames: 1,
    };
    output.apply(quieter);
    let faded = {
        level(&mut output);
        level(&mut output)
    };
    assert_near(faded, alone);
    output.apply(AudioCommand::Stop {
        player: 3,
        frames: 0,
    });
    level(&mut output);
    assert_eq!(level(&mut output).map(f32::to_bits), [0; 2]);
    let playing = output.report().metrics.map(|m| m.sequence_players);
    assert_eq!(playing, Some(1));
    Ok(())
}
