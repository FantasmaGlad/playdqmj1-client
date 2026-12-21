use core::time::Duration;

use playdqmj1_audio::{
    AudioCommand, AudioQuality, CommandMemory, LoadMeter, MasterVolume, MeasureGap, OutputFault,
    OutputState, Recovery, SynthesisLoad,
};

const fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn load_is_the_render_time_over_the_buffer_time_per_second_of_sound() {
    let mut meter = LoadMeter::new(48_000);
    assert_eq!(meter.load(), Err(MeasureGap::FirstWindow));
    for _ in 0..99 {
        meter.record(Duration::from_micros(100), 480);
    }
    assert_eq!(meter.load(), Err(MeasureGap::FirstWindow));
    meter.record(ms(5), 480);
    let first = Ok(SynthesisLoad {
        mean_ppm: 14_900,
        max_ppm: 500_000,
    });
    assert_eq!(meter.load(), first);
    meter.record(ms(5), 480);
    assert_eq!(meter.load(), first);
    for _ in 0..99 {
        meter.record(ms(0), 480);
    }
    assert_eq!(
        meter.load(),
        Ok(SynthesisLoad {
            mean_ppm: 5_000,
            max_ppm: 500_000
        })
    );
}

#[test]
fn a_render_longer_than_its_buffer_reads_above_full_load() {
    let mut meter = LoadMeter::new(100);
    meter.record(ms(1_500), 100);
    assert_eq!(
        meter.load(),
        Ok(SynthesisLoad {
            mean_ppm: 1_500_000,
            max_ppm: 1_500_000
        })
    );
    meter.record(ms(1), 0);
    assert_eq!(meter.load().map(|load| load.max_ppm), Ok(1_500_000));
}

#[test]
fn retries_wait_longer_after_each_failure_up_to_a_bound() {
    let mut recovery = Recovery::new(ms(0));
    assert_eq!(recovery.until_retry(ms(0)), Some(ms(0)));
    for expected in [250, 500, 1_000, 2_000, 4_000, 8_000, 8_000] {
        recovery.failed(OutputFault::DeviceUnavailable, ms(100));
        assert_eq!(
            recovery.state(),
            OutputState::Down(OutputFault::DeviceUnavailable)
        );
        assert_eq!(recovery.until_retry(ms(100)), Some(ms(expected)));
        assert_eq!(recovery.until_retry(ms(100 + expected)), Some(ms(0)));
    }
    for _ in 0..64 {
        recovery.failed(OutputFault::NoDevice, ms(100));
    }
    assert_eq!(recovery.until_retry(ms(100)), Some(ms(8_000)));
}

#[test]
fn a_stream_that_fails_soon_after_opening_keeps_its_growing_wait() {
    let mut recovery = Recovery::new(ms(0));
    recovery.failed(OutputFault::DeviceBusy, ms(0));
    recovery.opened(ms(250));
    assert_eq!(recovery.state(), OutputState::Live);
    assert_eq!(recovery.until_retry(ms(250)), None);
    assert!(!recovery.is_stalled(480, ms(260)));
    recovery.failed(OutputFault::DeviceBusy, ms(300));
    assert_eq!(recovery.until_retry(ms(300)), Some(ms(500)));
    recovery.opened(ms(800));
    assert!(!recovery.is_stalled(960, ms(2_700)));
    assert!(!recovery.is_stalled(1_440, ms(4_600)));
    assert!(!recovery.is_stalled(1_920, ms(6_500)));
    assert!(!recovery.is_stalled(2_400, ms(8_800)));
    recovery.failed(OutputFault::DeviceBusy, ms(9_000));
    assert_eq!(recovery.until_retry(ms(9_000)), Some(ms(250)));
}

#[test]
fn a_live_stream_without_progress_is_stalled() {
    let mut recovery = Recovery::new(ms(0));
    assert!(!recovery.is_stalled(0, ms(60_000)));
    recovery.opened(ms(0));
    assert!(!recovery.is_stalled(480, ms(1_900)));
    assert!(!recovery.is_stalled(480, ms(3_899)));
    assert!(recovery.is_stalled(480, ms(3_900)));
}

#[test]
fn a_replay_restores_the_last_settings_before_the_sequence() {
    let mut memory = CommandMemory::default();
    assert_eq!(memory.replay().count(), 0);
    for command in [
        AudioCommand::LoadSdat(vec![1]),
        AudioCommand::Play(3),
        AudioCommand::SetMasterVolume(MasterVolume::MUTE),
        AudioCommand::SetQuality(AudioQuality::High),
        AudioCommand::Play(5),
        AudioCommand::SetQuality(AudioQuality::Classic),
    ] {
        memory.remember(&command);
    }
    let replay: Vec<AudioCommand> = memory.replay().collect();
    assert_eq!(
        replay,
        [
            AudioCommand::SetQuality(AudioQuality::Classic),
            AudioCommand::SetMasterVolume(MasterVolume::MUTE),
            AudioCommand::LoadSdat(vec![1]),
            AudioCommand::Play(5),
        ]
    );
}
