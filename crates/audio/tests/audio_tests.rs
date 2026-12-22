use std::borrow::Cow;
use std::sync::Arc;

use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality, extract_sequence};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::nds::Rom;

#[test]
fn two_players_run_side_by_side_without_shared_state() {
    let mut first = AudioPlayer::new(48_000);
    let second = AudioPlayer::new(44_100);
    first.apply(AudioCommand::SetQuality(AudioQuality::Classic));
    let facts = |player: &AudioPlayer| player.report().metrics.map(|m| (m.quality, m.sample_rate));
    assert_eq!(facts(&first), Some((AudioQuality::Classic, 48_000)));
    assert_eq!(facts(&second), Some((AudioQuality::Ultra, 44_100)));
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn real_eur_rom_sdat_synthesizes_finite_stereo_audio() -> Result<(), String> {
    let rom_path = std::env::var_os("PLAYDQMJ1_ROM_EUR")
        .ok_or_else(|| "PLAYDQMJ1_ROM_EUR is not set".to_owned())?;
    let bytes = std::fs::read(&rom_path).map_err(|e| format!("{}: {e}", rom_path.display()))?;
    let rom = Rom::parse(&bytes).map_err(|e| format!("{e}"))?;
    let raw_sdat = rom
        .nitrofs()
        .file_by_path(rom.profile().sdat_path)
        .ok_or_else(|| "missing sdat".to_owned())?
        .map_err(|e| format!("{e}"))?;
    let sdat = Sdat::parse(raw_sdat).map_err(|e| format!("{e}"))?;

    for quality in [
        AudioQuality::Ultra,
        AudioQuality::High,
        AudioQuality::Classic,
    ] {
        let mut player = AudioPlayer::new(48_000);
        player.apply(AudioCommand::SetQuality(quality));
        let mut audible = 0;
        for (index, info) in sdat.sequences().iter().enumerate() {
            if info.is_none() {
                continue;
            }
            let sequence = extract_sequence(sdat.index(), index, |range| {
                raw_sdat.get(range).map(Cow::Borrowed)
            })
            .map_err(|e| format!("sequence {index}: {e}"))?;
            assert_eq!(sequence.rejected_waves(), 0);
            assert_eq!(sequence.rejected_instruments(), 0);
            player.apply(AudioCommand::Play(Arc::new(sequence)));
            let mut pcm = vec![0.0f32; 9_600];
            player.render(&mut pcm);
            assert!(pcm.iter().all(|s| (-1.0..=1.0).contains(s)));
            audible += usize::from(pcm.iter().any(|&s| s.abs() > 1e-4));
        }
        assert!(audible >= 100, "{quality:?}: {audible}");
    }
    Ok(())
}

#[test]
fn a_player_without_a_sequence_is_silent_and_accepts_quality() {
    let mut player = AudioPlayer::new(48_000);
    player.apply(AudioCommand::SetQuality(AudioQuality::Classic));
    let report = player.report();
    assert_eq!(report.rejected_commands, 0);
    assert_eq!(
        report.metrics.map(|m| m.quality),
        Some(AudioQuality::Classic)
    );
    let mut out = vec![1.0f32; 64];
    player.render(&mut out);
    assert!(out.iter().all(|s| *s == 0.0));
}

#[test]
fn commands_round_trip_through_parts_and_malformed_parts_are_rejected() {
    let commands = [
        AudioCommand::SetQuality(AudioQuality::Classic),
        AudioCommand::SetQuality(AudioQuality::Ultra),
    ];
    for command in commands {
        let (tag, payload) = command.clone().into_parts();
        assert_eq!(AudioCommand::from_parts(tag, payload), Some(command));
    }
    assert_eq!(AudioCommand::from_parts(0, Vec::new()), None);
    assert_eq!(AudioCommand::from_parts(1, b"SDAT".to_vec()), None);
    assert_eq!(AudioCommand::from_parts(2, vec![0, 0, 0]), None);
    assert_eq!(AudioCommand::from_parts(3, vec![7]), None);
    assert_eq!(AudioCommand::from_parts(3, Vec::new()), None);
}

#[test]
fn player_reports_round_trip_through_words() {
    use playdqmj1_audio::{PlayerReport, REPORT_WORDS};
    let empty = PlayerReport::default();
    assert_eq!(PlayerReport::from_words(&empty.to_words()), Some(empty));
    let player = AudioPlayer::new(48_000);
    let mut report = player.report();
    report.rejected_commands = 1;
    assert_eq!(PlayerReport::from_words(&report.to_words()), Some(report));
    let mut words = report.to_words();
    words[0] = 2;
    assert_eq!(PlayerReport::from_words(&words), None);
    let mut words = report.to_words();
    words[5] = 9;
    assert_eq!(PlayerReport::from_words(&words), None);
    assert_eq!(PlayerReport::from_words(&[0; REPORT_WORDS - 1]), None);
}
