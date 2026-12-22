use playdqmj1_audio::{AudioCommand, AudioPlayer, MasterVolume, VolumeRamp};

const SAMPLE_RATE: u32 = 48_000;
const RAMP_FRAMES: usize = 480;

fn volume(step: u8) -> Result<MasterVolume, String> {
    MasterVolume::from_step(step).ok_or_else(|| format!("step {step} refused"))
}

#[test]
fn every_step_keeps_a_stable_id_and_a_strictly_louder_gain() -> Result<(), String> {
    let mut previous = None;
    for step in 0..=20u8 {
        let current = volume(step)?;
        assert_eq!(current.step(), step);
        assert_eq!(current.id(), (u32::from(step) * 5).to_string());
        assert_eq!(current.percent().to_string(), current.id());
        if let Some(quieter) = previous {
            assert!(current.gain() > quieter);
        }
        previous = Some(current.gain());
    }
    assert_eq!(MasterVolume::MUTE.gain().to_bits(), 0.0f32.to_bits());
    assert_eq!(MasterVolume::FULL.gain().to_bits(), 1.0f32.to_bits());
    assert_eq!(volume(10)?.gain().to_bits(), 0.125f32.to_bits());
    assert_eq!(MasterVolume::default(), MasterVolume::FULL);
    assert_eq!(MasterVolume::from_step(21), None);
    Ok(())
}

#[test]
fn volume_commands_round_trip_and_refuse_steps_above_the_scale() -> Result<(), String> {
    for step in 0..=20u8 {
        let command = AudioCommand::SetMasterVolume(volume(step)?);
        assert_eq!(command.clone().into_parts(), (4, vec![step]));
        assert_eq!(AudioCommand::from_parts(4, vec![step]), Some(command));
    }
    assert_eq!(AudioCommand::from_parts(4, vec![21]), None);
    assert_eq!(AudioCommand::from_parts(4, vec![u8::MAX]), None);
    assert_eq!(AudioCommand::from_parts(4, Vec::new()), None);
    assert_eq!(AudioCommand::from_parts(4, vec![1, 1]), None);
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::SetMasterVolume(volume(7)?));
    assert_eq!(player.report().rejected_commands, 0);
    Ok(())
}

#[test]
fn a_mute_is_exact_silence_after_a_ten_millisecond_ramp() {
    let mut ramp = VolumeRamp::new(SAMPLE_RATE);
    ramp.ramp_to(MasterVolume::MUTE);
    let mut out = vec![-1.0f32; RAMP_FRAMES * 4];
    ramp.process(&mut out);
    let (ramped, settled) = out.split_at(RAMP_FRAMES * 2);
    assert!(ramped[..RAMP_FRAMES * 2 - 2].iter().all(|s| *s < 0.0));
    assert!(settled.iter().all(|s| s.to_bits() == 0));
}

#[test]
fn a_ramp_lasts_ten_milliseconds_at_every_rate() {
    for sample_rate in [8_000, 22_050, 44_100, 48_000, 96_000, 192_000] {
        let mut ramp = VolumeRamp::new(sample_rate);
        ramp.ramp_to(MasterVolume::MUTE);
        let mut out = vec![1.0f32; sample_rate as usize / 10];
        ramp.process(&mut out);
        let ramped = out.iter().take_while(|sample| **sample > 0.0).count() / 2;
        let milliseconds = (ramped + 1) as f32 * 1_000.0 / sample_rate as f32;
        assert!(
            (milliseconds - 10.0).abs() < 0.05,
            "{sample_rate}: {milliseconds}"
        );
    }
}

#[test]
fn a_ramp_is_linear_and_restarts_from_the_current_gain() -> Result<(), String> {
    let mut ramp = VolumeRamp::new(SAMPLE_RATE);
    let mut out = vec![1.0f32; RAMP_FRAMES * 6];
    ramp.ramp_to(MasterVolume::MUTE);
    ramp.process(&mut out[..RAMP_FRAMES]);
    ramp.ramp_to(volume(18)?);
    ramp.process(&mut out[RAMP_FRAMES..]);
    let mut previous = 1.0f32;
    for frame in out.as_chunks::<2>().0 {
        assert_eq!(frame[0].to_bits(), frame[1].to_bits());
        assert!((frame[0] - previous).abs() <= 1.0 / RAMP_FRAMES as f32 + f32::EPSILON);
        previous = frame[0];
    }
    assert!((out[RAMP_FRAMES - 1] - 0.5).abs() < 1e-3);
    assert_eq!(previous.to_bits(), volume(18)?.gain().to_bits());
    Ok(())
}

#[test]
fn a_ramp_does_not_depend_on_the_block_size() -> Result<(), String> {
    let signal: Vec<f32> = (0..8_192u16).map(|i| f32::from(i % 97) / 97.0).collect();
    let render = |frames: usize| -> Result<Vec<u32>, String> {
        let mut ramp = VolumeRamp::new(SAMPLE_RATE);
        ramp.ramp_to(volume(3)?);
        let mut out = signal.clone();
        for block in out.chunks_mut(frames * 2) {
            ramp.process(block);
        }
        Ok(out.iter().map(|s| s.to_bits()).collect())
    };
    let whole = render(4_096)?;
    for frames in [1, 128, 1_024] {
        assert_eq!(render(frames)?, whole);
    }
    Ok(())
}
