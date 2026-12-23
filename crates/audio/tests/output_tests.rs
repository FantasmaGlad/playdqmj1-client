use core::time::Duration;
use std::sync::Arc;

use playdqmj1_audio::prepared::{SequenceParts, StreamHead, Summary, WaveFormat};
use playdqmj1_audio::{
    AudioCommand, AudioPlayer, AudioQuality, CommandMemory, LoadMeter, MasterVolume, MeasureGap,
    OutputFault, OutputNotice, OutputReport, OutputState, PlayerReport, PreparedSequence,
    PreparedStream, Recovery, SynthesisLoad, spread_stereo,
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

fn silence(sequence_id: u8, player: u8) -> Result<Arc<PreparedSequence>, String> {
    let mut bytes = b"SEQ1".to_vec();
    bytes.resize(32, 0);
    bytes[4] = sequence_id;
    bytes[15] = player;
    let sequence = PreparedSequence::from_bytes(bytes);
    sequence.map(Arc::new).ok_or(String::from("refused header"))
}

fn replayed(commands: &[AudioCommand]) -> Vec<AudioCommand> {
    let mut memory = CommandMemory::default();
    assert_eq!(memory.replay().count(), 0);
    for command in commands {
        memory.remember(command);
    }
    memory.replay().collect()
}

#[test]
fn a_replay_restores_the_last_settings_before_the_sequence() -> Result<(), String> {
    let last = silence(5, 0)?;
    let replay = replayed(&[
        AudioCommand::Play(silence(3, 0)?),
        AudioCommand::SetMasterVolume(MasterVolume::MUTE),
        AudioCommand::SetQuality(AudioQuality::High),
        AudioCommand::StopAll,
        AudioCommand::Play(Arc::clone(&last)),
        AudioCommand::SetQuality(AudioQuality::Classic),
    ]);
    assert_eq!(
        replay,
        [
            AudioCommand::SetQuality(AudioQuality::Classic),
            AudioCommand::SetMasterVolume(MasterVolume::MUTE),
            AudioCommand::Play(last),
        ]
    );
    Ok(())
}

#[test]
fn a_replay_restores_each_music_with_its_volume_and_pause_and_one_effect() -> Result<(), String> {
    let play = AudioCommand::Play;
    let [jingle, theme, effect] = [silence(1, 0)?, silence(2, 1)?, silence(4, 9)?];
    let pause = |player, paused| AudioCommand::Pause { player, paused };
    let fade = |player, volume, frames| AudioCommand::Fade {
        player,
        volume,
        frames,
    };
    let stop = |player| AudioCommand::Stop { player, frames: 10 };
    let requests = [
        play(Arc::clone(&theme)),
        fade(1, 60, 32),
        pause(1, true),
        play(silence(3, 4)?),
        play(Arc::clone(&jingle)),
        pause(4, true),
        play(Arc::clone(&effect)),
        stop(4),
        fade(7, 1, 1),
    ];
    let paused = [
        play(Arc::clone(&jingle)),
        play(Arc::clone(&theme)),
        fade(1, 60, 0),
        pause(1, true),
        play(effect),
    ];
    assert_eq!(replayed(&requests), paused);
    let ended = [&requests[..], &[stop(0), stop(9), pause(1, false)]].concat();
    assert_eq!(replayed(&ended), [play(theme), fade(1, 60, 0)]);
    let all = [&requests[..], &[AudioCommand::StopAll]].concat();
    assert_eq!(replayed(&all), []);
    Ok(())
}

fn stream(player: u8, priority: u8, looped: bool) -> Result<Arc<PreparedStream>, String> {
    let head = StreamHead {
        stream_id: 7,
        period: 736,
        volume: 100,
        priority,
        player,
        format: WaveFormat::Pcm8,
        voices: [Some(12 + player), None],
        len: 8,
        loop_start: looped.then_some(0),
    };
    let stream = PreparedStream::encode(&head, &[vec![0; 8]]);
    stream.map(Arc::new).ok_or(String::from("refused stream"))
}

#[test]
fn a_replay_restores_the_streams_that_never_end() -> Result<(), String> {
    let play = AudioCommand::PlayStream;
    let [wind, rain] = [stream(0, 64, true)?, stream(2, 64, true)?];
    let fade = |player, frames| AudioCommand::FadeStream {
        player,
        volume: 30,
        frames,
    };
    let stop = |player| AudioCommand::StopStream { player, frames: 0 };
    let requests = [
        play(Arc::clone(&wind)),
        play(stream(1, 64, false)?),
        play(stream(0, 63, false)?),
        play(Arc::clone(&rain)),
        fade(2, 40),
        fade(1, 40),
        stop(3),
    ];
    let endless = [play(Arc::clone(&wind)), play(rain), fade(2, 0)];
    assert_eq!(replayed(&requests), endless);
    let replaced = [&requests[..], &[play(stream(0, 64, false)?), stop(2)]].concat();
    assert_eq!(replayed(&replaced), []);
    let all = [&requests[..], &[AudioCommand::StopAll]].concat();
    assert_eq!(replayed(&all), []);
    Ok(())
}

fn sequence(player: u8, player_priority: u8, wait: u8) -> Result<AudioCommand, String> {
    let parts = SequenceParts {
        summary: Summary {
            player,
            player_priority,
            ..Summary::default()
        },
        bytecode: &[0x80, 0x80 | wait, 0x7F, 0xFF],
        ..SequenceParts::default()
    };
    let sequence = PreparedSequence::encode(&parts).ok_or("refused sequence")?;
    Ok(AudioCommand::Play(Arc::new(sequence)))
}

#[derive(Debug)]
struct Line {
    memory: CommandMemory,
    player: AudioPlayer,
}

impl Line {
    fn new() -> Self {
        Self {
            memory: CommandMemory::default(),
            player: AudioPlayer::new(48_000),
        }
    }

    fn send(&mut self, command: &AudioCommand) {
        self.memory.remember(command);
        self.player.apply(command.clone());
    }

    fn play_for(&mut self, seconds: usize) {
        self.player.render(&mut vec![0.0; seconds * 96_000]);
        self.memory.forget_ended(&self.player.report());
    }

    fn reopen(&mut self) -> Vec<AudioCommand> {
        let commands: Vec<_> = self.memory.replay().collect();
        self.player = AudioPlayer::new(48_000);
        for command in &commands {
            self.player.apply(command.clone());
        }
        commands
    }
}

#[test]
fn a_replay_leaves_out_the_sounds_that_ended() -> Result<(), String> {
    let [theme, jingle, effect] = [
        sequence(0, 64, 10)?,
        sequence(1, 64, 0)?,
        sequence(9, 64, 0)?,
    ];
    let wind = AudioCommand::PlayStream(stream(0, 64, true)?);
    let voice = AudioCommand::PlayStream(stream(1, 64, false)?);
    let mut line = Line::new();
    for command in [&theme, &jingle, &effect, &wind, &voice] {
        line.send(command);
    }
    line.memory.forget_ended(&line.player.report());
    line.play_for(2);
    assert_eq!(line.reopen(), [theme.clone(), wind.clone()]);
    line.play_for(1);
    line.send(&effect);
    line.play_for(0);
    assert_eq!(line.reopen(), [theme, effect, wind.clone()]);
    line.play_for(20);
    assert_eq!(line.reopen(), [wind]);
    Ok(())
}

#[test]
fn a_sound_on_its_way_to_the_output_is_never_taken_for_an_ended_one() -> Result<(), String> {
    let [first, next] = [sequence(0, 64, 0)?, sequence(0, 64, 1)?];
    let mut line = Line::new();
    line.send(&first);
    line.play_for(2);
    line.memory.remember(&next);
    line.play_for(1);
    line.memory.forget_ended(&PlayerReport::default());
    assert_eq!(line.reopen(), std::slice::from_ref(&next));
    line.memory.forget_ended(&AudioPlayer::new(48_000).report());
    assert_eq!(line.reopen(), std::slice::from_ref(&next));
    line.play_for(3);
    assert_eq!(line.reopen(), []);
    Ok(())
}

#[test]
fn a_replay_leaves_out_the_sounds_that_a_stronger_one_refused() -> Result<(), String> {
    let play = AudioCommand::PlayStream;
    let [strong, weak, equal] = [
        sequence(0, 64, 100)?,
        sequence(0, 63, 100)?,
        sequence(0, 64, 101)?,
    ];
    let refused = replayed(&[strong.clone(), weak]);
    assert_eq!(refused, std::slice::from_ref(&strong));
    assert_eq!(replayed(&[strong, equal.clone()]), [equal]);
    let [loud, quiet] = [sequence(9, 64, 1)?, sequence(4, 0, 1)?];
    assert_eq!(replayed(&[loud, quiet.clone()]), [quiet]);
    let [voice, wind] = [play(stream(0, 64, false)?), play(stream(0, 63, true)?)];
    let mut line = Line::new();
    line.send(&voice);
    line.send(&wind);
    assert_eq!(line.player.report().rejected_commands, 1);
    assert_eq!(line.reopen(), []);
    line.send(&wind);
    assert_eq!(line.reopen(), [wind]);
    Ok(())
}

#[test]
fn a_replay_plays_the_sound_the_player_holds_and_not_the_stronger_one_that_ended()
-> Result<(), String> {
    let play = AudioCommand::PlayStream;
    let [strong, weak, weaker] = [
        sequence(9, 64, 0)?,
        sequence(9, 10, 100)?,
        sequence(9, 5, 100)?,
    ];
    let (voice, wind) = (stream(0, 64, false)?, stream(0, 63, true)?);
    let mut line = Line::new();
    line.send(&strong);
    line.send(&play(voice));
    line.player.render(&mut vec![0.0; 96_000 * 2]);
    for command in [&weak, &weaker, &play(Arc::clone(&wind))] {
        line.send(command);
    }
    assert_eq!(line.player.report().rejected_commands, 1);
    line.play_for(1);
    assert_eq!(line.reopen(), [weak, play(wind)]);

    let mut line = Line::new();
    for command in [&strong, &weaker] {
        line.send(command);
    }
    line.play_for(0);
    assert_eq!(line.reopen(), [strong]);
    line.play_for(20);
    assert_eq!(line.reopen(), []);
    Ok(())
}

#[test]
fn a_latency_that_is_absent_or_too_long_to_count_is_named_and_never_cut() {
    let mut output = OutputReport::worklet();
    assert_eq!(output.latency_us, Err(MeasureGap::NoTimestamp));
    output.set_latency(Some(Duration::from_micros(21_333)));
    assert_eq!(output.latency_us, Ok(21_333));
    for latency in [None, Some(Duration::from_secs(4_295))] {
        output.set_latency(latency);
        assert_eq!(output.latency_us, Err(MeasureGap::NoTimestamp));
    }
}

#[test]
fn output_reports_round_trip_through_words_and_refuse_unknown_codes() {
    use OutputFault as Fault;
    let load = SynthesisLoad {
        mean_ppm: 3_000,
        max_ppm: 9_000,
    };
    let measured = OutputReport {
        state: OutputState::Live,
        notice: Some(OutputNotice::RealtimeDenied),
        load: Ok(load),
        latency_us: Ok(21_333),
    };
    let mut reports = vec![OutputReport::default(), OutputReport::worklet(), measured];
    for fault in [
        Fault::NoDevice,
        Fault::DeviceUnavailable,
        Fault::DeviceBusy,
        Fault::HostUnavailable,
        Fault::PermissionDenied,
        Fault::UnsupportedConfig,
        Fault::StreamFailed,
        Fault::Stalled,
    ] {
        reports.push(OutputReport::without_measures(OutputState::Down(fault)));
    }
    for gap in [MeasureGap::FirstWindow, MeasureGap::NoTimestamp] {
        reports.push(OutputReport {
            load: Err(gap),
            latency_us: Err(gap),
            ..measured
        });
    }
    for output in reports {
        let report = PlayerReport {
            output,
            ..PlayerReport::default()
        };
        assert_eq!(PlayerReport::from_words(&report.to_words()), Some(report));
    }
    let words = PlayerReport::default().to_words();
    for (index, code) in [(18, 10), (19, 3), (20, 5), (23, 5), (18, u32::MAX)] {
        let mut unknown = words;
        unknown[index] = code;
        assert_eq!(PlayerReport::from_words(&unknown), None);
    }
}

#[test]
fn stereo_spreads_over_the_device_channels() {
    let stereo = [0.5, -0.25, 1.0, 0.0];
    let mut mono = [9.0; 2];
    spread_stereo(&stereo, &mut mono, 1);
    assert_eq!(mono, [0.125, 0.5]);
    let mut quad = [9.0; 8];
    spread_stereo(&stereo, &mut quad, 4);
    assert_eq!(quad, [0.5, -0.25, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
}
