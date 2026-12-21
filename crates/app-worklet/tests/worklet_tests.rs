use playdqmj1_audio::{AudioCommand, AudioQuality, MeasureGap, OutputState, PlayerReport};
use playdqmj1_worklet::{MAX_FRAMES, WorkletPlayer};

#[test]
fn malformed_commands_are_counted_and_rendering_is_bounded() {
    let mut player = WorkletPlayer::new(48_000);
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
}

#[test]
fn a_volume_above_the_scale_is_refused_and_counted() {
    let mut player = WorkletPlayer::new(48_000);
    assert!(player.apply(4, vec![20]));
    assert!(!player.apply(4, vec![21]));
    let report = PlayerReport::from_words(&player.report());
    assert_eq!(report.map(|r| r.rejected_commands), Some(1));
}

#[test]
fn the_report_counts_frames_and_names_the_measures_a_worklet_cannot_take() {
    let mut player = WorkletPlayer::new(48_000);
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
        Some(Err(MeasureGap::MeasuredByPage))
    );
}
