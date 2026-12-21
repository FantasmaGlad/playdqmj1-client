use playdqmj1_audio::{AudioCommand, AudioQuality, PlayerReport};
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
