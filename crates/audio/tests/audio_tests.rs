use std::borrow::Cow;
use std::sync::Arc;

use playdqmj1_audio::{
    AdsrEnvelope, AudioQuality, DS_CHANNELS, DsSynth, EnvStage, MAX_TICK_EVENTS, SeqEvent,
    SseqPlayer, extract_sequence,
};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::nds::Rom;

#[test]
fn adsr_envelope_progresses_through_all_stages() {
    let mut env = AdsrEnvelope::from_ds(127, 127, 64, 127, 48_000.0);
    assert_eq!(env.stage, EnvStage::Attack);
    for _ in 0..4096 {
        let lvl = env.next_gain();
        assert!((0.0..=1.0).contains(&lvl));
    }
    env.note_off();
    assert_eq!(env.stage, EnvStage::Release);
    for _ in 0..4096 {
        let _ = env.next_gain();
    }
    assert!(!env.is_active());
}

#[test]
fn sequencer_emits_notes_and_handles_tempo_and_wait() {
    let bytecode = vec![
        0xE1, 140, 0, 0xC1, 100, 0xC0, 64, 0x3C, 110, 4, 0x80, 2, 0x40, 100, 4, 0xFF,
    ];
    let mut player = SseqPlayer::new(bytecode);
    let mut events = Vec::new();

    player.tick(&mut events);
    assert_eq!(player.tempo_bpm(), 140);
    assert_eq!(events.first(), Some(&SeqEvent::Tempo(140)));
    assert!(events.iter().any(|ev| matches!(
        ev,
        SeqEvent::NoteOn {
            note: 60,
            velocity: 110,
            ..
        }
    )));

    player.tick(&mut events);
    assert_eq!(events.len(), 0);

    player.tick(&mut events);
    assert!(events.iter().any(|ev| matches!(
        ev,
        SeqEvent::NoteOn {
            note: 64,
            velocity: 100,
            ..
        }
    )));
}

#[test]
fn the_busiest_tick_fits_the_reserved_events() {
    let mut bytecode: Vec<u8> = (1..16).flat_map(|track| [0x93, track, 75, 0, 0]).collect();
    bytecode.extend([0xC1, 100].repeat(600));
    let mut player = SseqPlayer::new(bytecode);
    let mut events = Vec::with_capacity(MAX_TICK_EVENTS);
    let reserved = events.capacity();
    player.tick(&mut events);
    assert_eq!(events.len(), MAX_TICK_EVENTS - 15);
    player.tick(&mut events);
    assert_eq!(events.len(), MAX_TICK_EVENTS);
    assert_eq!(events.capacity(), reserved);
}

#[test]
fn dual_synth_instances_run_independently_in_parallel() {
    assert_eq!(DS_CHANNELS, 16);
    let mut synth_a = DsSynth::new(48_000);
    let synth_b = DsSynth::new(44_100);
    synth_a.set_quality(AudioQuality::Classic);
    assert_eq!(synth_a.metrics().quality, AudioQuality::Classic);
    assert_eq!(synth_b.metrics().quality, AudioQuality::Ultra);
    assert_eq!(synth_a.metrics().sample_rate, 48_000);
    assert_eq!(synth_b.metrics().sample_rate, 44_100);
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

    let mut synth = DsSynth::new(48_000);
    assert_eq!(synth.quality(), AudioQuality::Ultra);
    for quality in [
        AudioQuality::Ultra,
        AudioQuality::High,
        AudioQuality::Classic,
    ] {
        synth.set_quality(quality);
        let mut audible = false;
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
            synth.play(Arc::new(sequence));
            let mut pcm = vec![0.0f32; 9_600];
            synth.render_interleaved(&mut pcm);
            assert!(
                pcm.iter()
                    .all(|s| s.is_finite() && (-1.0..=1.0).contains(s))
            );
            audible |= pcm.iter().any(|&s| s.abs() > 1e-4);
        }
        assert!(audible);
    }
    Ok(())
}

#[test]
fn player_refuses_a_whole_archive_and_accepts_quality() {
    use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality};
    let mut player = AudioPlayer::new(48_000);
    player.apply(AudioCommand::LoadSdat(vec![0; 16]));
    player.apply(AudioCommand::SetQuality(AudioQuality::Classic));
    let report = player.report();
    assert_eq!(report.rejected_commands, 1);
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
    use playdqmj1_audio::{AudioCommand, AudioQuality};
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
    use playdqmj1_audio::{AudioCommand, AudioPlayer, PlayerReport, REPORT_WORDS};
    let empty = PlayerReport::default();
    assert_eq!(PlayerReport::from_words(&empty.to_words()), Some(empty));
    let mut player = AudioPlayer::new(48_000);
    player.apply(AudioCommand::LoadSdat(Vec::new()));
    let report = player.report();
    assert_eq!(PlayerReport::from_words(&report.to_words()), Some(report));
    let mut words = report.to_words();
    words[0] = 2;
    assert_eq!(PlayerReport::from_words(&words), None);
    let mut words = report.to_words();
    words[5] = 9;
    assert_eq!(PlayerReport::from_words(&words), None);
    assert_eq!(PlayerReport::from_words(&[0; REPORT_WORDS - 1]), None);
}
