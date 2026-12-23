use std::sync::Arc;

use playdqmj1_audio::prepared::{SequenceParts, StreamHead, Summary, WaveFormat};
use playdqmj1_audio::{
    AudioCommand, AudioQuality, CommandMemory, MeasureGap, OutputState, PlayerReport,
    PreparedSequence, PreparedStream,
};
use playdqmj1_worklet::{MAX_FRAMES, WorkletPlayer};

#[test]
fn malformed_commands_are_counted_and_rendering_is_bounded() -> Result<(), String> {
    let mut player = WorkletPlayer::new(48_000)?;
    assert!(!player.apply(0xFF, Vec::new()));
    let (tag, payload) = AudioCommand::SetQuality(AudioQuality::High).into_parts();
    assert!(player.apply(tag, payload));
    assert_eq!(player.render(MAX_FRAMES * 4), MAX_FRAMES);
    let report = PlayerReport::from_words(&player.report());
    assert_eq!(report.map(|r| r.rejected_commands), Some(1));
    assert_eq!(
        report.and_then(|r| r.metrics).map(|m| m.quality),
        Some(AudioQuality::High)
    );
    Ok(())
}

#[test]
fn a_volume_above_the_scale_is_refused_and_counted() -> Result<(), String> {
    let mut player = WorkletPlayer::new(48_000)?;
    assert!(player.apply(4, vec![20]));
    assert!(!player.apply(4, vec![21]));
    let report = PlayerReport::from_words(&player.report());
    assert_eq!(report.map(|r| r.rejected_commands), Some(1));
    Ok(())
}

#[test]
fn every_command_crosses_the_boundary_and_a_bad_one_is_counted() -> Result<(), String> {
    let mut player = WorkletPlayer::new(48_000)?;
    let mut empty = b"SEQ1".to_vec();
    empty.resize(32, 0);
    let mut stream = b"STR1".to_vec();
    stream.extend([0, 0, 224, 2, 127, 64, 0, 0, 12, 0xFF, 0, 0]);
    stream.extend([1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
    stream.resize(24 + 129 * 2, 0);
    for (tag, payload) in [
        (2, empty.clone()),
        (2, empty),
        (5, vec![]),
        (6, vec![0, 10, 0]),
        (7, vec![0, 1]),
        (8, vec![0, 64, 16, 0]),
        (9, stream.clone()),
        (9, stream),
        (10, vec![0, 10, 0]),
        (11, vec![3, 64, 16, 0]),
    ] {
        assert!(player.apply(tag, payload.clone()), "{tag} {payload:?}");
        player.render(128);
    }
    for (tag, payload) in [(1, vec![0; 64]), (6, vec![32, 0, 0]), (9, vec![0])] {
        assert!(!player.apply(tag, payload));
    }
    let report = PlayerReport::from_words(&player.report());
    assert_eq!(report.map(|r| r.rejected_commands), Some(3));
    assert_eq!(report.map(|r| r.applied_commands), Some(13));
    Ok(())
}

#[test]
fn the_report_counts_frames_and_names_the_measures_a_worklet_cannot_take() -> Result<(), String> {
    let mut player = WorkletPlayer::new(48_000)?;
    for _ in 0..4 {
        player.render(128);
    }
    let report = PlayerReport::from_words(&player.report());
    let frames = report.and_then(|r| r.metrics).map(|m| m.frames_rendered);
    assert_eq!(frames, Some(512));
    let output = report.map(|r| r.output);
    assert_eq!(output.map(|o| o.state), Some(OutputState::Live));
    assert_eq!(
        output.map(|o| o.load),
        Some(Err(MeasureGap::NoWorkletClock))
    );
    assert_eq!(
        output.map(|o| o.latency_us),
        Some(Err(MeasureGap::NoTimestamp))
    );
    Ok(())
}

fn sequence(player: u8, bytecode: &[u8]) -> Result<AudioCommand, String> {
    let parts = SequenceParts {
        summary: Summary {
            player,
            ..Summary::default()
        },
        bytecode,
        ..SequenceParts::default()
    };
    let sequence = PreparedSequence::encode(&parts).ok_or("refused sequence")?;
    Ok(AudioCommand::Play(Arc::new(sequence)))
}

#[test]
fn a_rebuilt_worklet_plays_the_music_again_without_the_effect_that_ended() -> Result<(), String> {
    let theme = sequence(0, &[0x80, 0xFF, 0x7F, 0xFF])?;
    let effect = sequence(9, &[0x80, 4, 0xFF])?;
    let mut memory = CommandMemory::default();
    let mut player = WorkletPlayer::new(48_000)?;
    let mut send = |command: &AudioCommand, memory: &mut CommandMemory| {
        memory.remember(command);
        let (tag, payload) = command.clone().into_parts();
        assert!(player.apply(tag, payload));
        for _ in 0..48 {
            player.render(MAX_FRAMES);
        }
        PlayerReport::from_words(&player.report()).ok_or("the report is refused")
    };
    send(&theme, &mut memory)?;
    let report = send(&effect, &mut memory)?;
    memory.forget_ended(&report);
    assert_eq!(memory.replay().collect::<Vec<_>>(), [theme]);
    Ok(())
}

#[test]
fn the_worklet_frees_the_streams_that_are_over() -> Result<(), String> {
    let head = StreamHead {
        stream_id: 0,
        period: 736,
        volume: 127,
        priority: 64,
        player: 0,
        format: WaveFormat::Pcm8,
        voices: [Some(12), None],
        len: 8,
        loop_start: Some(0),
    };
    let stream = PreparedStream::encode(&head, &[vec![0; 8]]).ok_or("refused stream")?;
    let (tag, payload) = AudioCommand::PlayStream(Arc::new(stream)).into_parts();
    let mut player = WorkletPlayer::new(48_000)?;
    for _ in 0..64 {
        assert!(player.apply(tag, payload.clone()));
        player.render(MAX_FRAMES);
    }
    let report = PlayerReport::from_words(&player.report());
    assert_eq!(report.map(|r| r.rejected_commands), Some(0));
    Ok(())
}

#[test]
fn an_output_that_the_synthesizer_cannot_follow_is_refused() {
    for rate in [8_000, 44_100, 192_000] {
        assert!(WorkletPlayer::new(rate).is_ok(), "{rate}");
    }
    for rate in [0, 7_999, 192_001, 384_000] {
        let refused = WorkletPlayer::new(rate).err();
        assert_eq!(refused, Some(format!("no sound at {rate} Hz")));
    }
}
