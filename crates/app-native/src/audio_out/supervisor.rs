use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TrySendError};
use std::time::{Duration, Instant};

use cpal::ErrorKind;
use playdqmj1_audio::{
    AudioCommand, CommandMemory, OutputFault, OutputState, PlayerReport, Recovery,
};

use super::devices::SoundNodes;
use super::faults::{StreamEvent, classify};
use super::renderer::{COMMAND_SLOTS, ControlPorts, RenderPorts, Shared, lock, ports};

const WATCH: Duration = Duration::from_millis(250);
const RESEND: Duration = Duration::from_millis(5);
const ASK_AGAIN: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub enum Event {
    Command(AudioCommand),
    Stream { generation: u32, kind: ErrorKind },
    Stop,
}

pub struct StreamLink {
    events: Sender<Event>,
    pub shared: Arc<Shared>,
    generation: u32,
}

impl StreamLink {
    pub fn on_error(&self, kind: ErrorKind) {
        if kind == ErrorKind::Xrun {
            self.shared.xruns.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let generation = self.generation;
        if self
            .events
            .send(Event::Stream { generation, kind })
            .is_err()
        {
            *lock(&self.shared.status) = (OutputState::Down(OutputFault::StreamFailed), None);
        }
    }
}

#[derive(Debug)]
struct MissingDevice {
    nodes: SoundNodes,
    since: Duration,
}

pub struct Supervisor<S, F, N> {
    open: F,
    nodes: N,
    missing: Option<MissingDevice>,
    stream: Option<(S, ControlPorts)>,
    events: Sender<Event>,
    shared: Arc<Shared>,
    desired: CommandMemory,
    pending: VecDeque<AudioCommand>,
    recovery: Recovery,
    generation: u32,
}

impl<S, F, N> Supervisor<S, F, N>
where
    F: FnMut(RenderPorts, StreamLink) -> Result<S, OutputFault>,
    N: FnMut() -> Option<SoundNodes>,
{
    pub fn new(open: F, nodes: N, events: Sender<Event>, shared: Arc<Shared>) -> Self {
        Self {
            open,
            nodes,
            missing: None,
            stream: None,
            events,
            shared,
            desired: CommandMemory::default(),
            pending: VecDeque::new(),
            recovery: Recovery::new(Duration::ZERO),
            generation: 0,
        }
    }

    pub fn run(mut self, events: &Receiver<Event>) {
        let start = Instant::now();
        let clock = || start.elapsed();
        loop {
            self.step(clock);
            match events.recv_timeout(self.next_wake(clock())) {
                Ok(Event::Command(command)) => self.command(command, clock()),
                Ok(Event::Stream { generation, kind }) => {
                    self.stream_event(generation, kind, clock());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn next_wake(&self, now: Duration) -> Duration {
        if !self.pending.is_empty() {
            return RESEND;
        }
        self.recovery.until_retry(now).unwrap_or(WATCH)
    }

    fn step(&mut self, clock: impl Fn() -> Duration) {
        let now = clock();
        if self.recovery.is_stalled(self.shared.frames(), now) {
            self.fail(OutputFault::Stalled, now);
        }
        if self.recovery.until_retry(now) == Some(Duration::ZERO) {
            self.retry(clock);
        }
        self.forward();
    }

    fn command(&mut self, command: AudioCommand, now: Duration) {
        let asked = |missing: &mut MissingDevice| now.saturating_sub(missing.since) >= ASK_AGAIN;
        self.missing.take_if(asked);
        self.forget_ended_sounds();
        self.desired.remember(&command);
        if self.stream.is_some() {
            self.pending.push_back(command);
        }
    }

    fn stream_event(&mut self, generation: u32, kind: ErrorKind, now: Duration) {
        if generation != self.generation || self.stream.is_none() {
            return;
        }
        match classify(kind) {
            StreamEvent::Notice(notice) => lock(&self.shared.status).1 = Some(notice),
            StreamEvent::Fault(fault) => self.fail(fault, now),
        }
    }

    fn forget_ended_sounds(&mut self) {
        let report = *lock(&self.shared.live);
        self.desired.forget_ended(&report);
    }

    fn fail(&mut self, fault: OutputFault, now: Duration) {
        self.forget_ended_sounds();
        self.stream = None;
        self.pending.clear();
        self.recovery.failed(fault, now);
        *lock(&self.shared.status) = (self.recovery.state(), None);
    }

    fn retry(&mut self, clock: impl Fn() -> Duration) {
        let nodes = (self.nodes)();
        let known = self.missing.as_ref().map(|missing| &missing.nodes);
        if let OutputState::Down(fault) = self.recovery.state()
            && known.is_some()
            && known == nodes.as_ref()
        {
            self.recovery.failed(fault, clock());
            return;
        }
        self.reopen(&clock);
        let absent = matches!(
            self.recovery.state(),
            OutputState::Down(OutputFault::NoDevice | OutputFault::DeviceUnavailable)
        );
        self.missing = nodes.filter(|_| absent).map(|nodes| MissingDevice {
            nodes,
            since: clock(),
        });
    }

    fn reopen(&mut self, clock: impl Fn() -> Duration) {
        let (control, render) = ports();
        self.generation = self.generation.wrapping_add(1);
        *lock(&self.shared.live) = PlayerReport::default();
        let link = StreamLink {
            events: self.events.clone(),
            shared: Arc::clone(&self.shared),
            generation: self.generation,
        };
        let opened = (self.open)(render, link);
        let now = clock();
        match opened {
            Ok(stream) => {
                self.stream = Some((stream, control));
                self.pending = self.desired.replay().collect();
                self.recovery.opened(now);
                *lock(&self.shared.status) = (self.recovery.state(), None);
            }
            Err(fault) => self.fail(fault, now),
        }
    }

    fn forward(&mut self) {
        let Some((_, control)) = self.stream.as_ref() else {
            return;
        };
        control.retired.try_iter().for_each(drop);
        for _ in 0..COMMAND_SLOTS {
            let Some(command) = self.pending.pop_front() else {
                return;
            };
            match control.commands.try_send(command) {
                Ok(()) => {}
                Err(TrySendError::Full(command) | TrySendError::Disconnected(command)) => {
                    self.pending.push_front(command);
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::ffi::OsString;
    use std::rc::Rc;
    use std::sync::{Weak, mpsc};

    use playdqmj1_audio::prepared::{SequenceParts, StreamHead, Summary, WaveFormat};
    use playdqmj1_audio::{
        AudioQuality, MasterVolume, MeasureGap, OutputNotice, PreparedSequence, PreparedStream,
    };

    use super::super::renderer::{RETIRED_SLOTS, Renderer};
    use super::*;

    const RATE: u32 = 48_000;

    #[derive(Default)]
    struct Bench {
        renderers: Vec<Renderer>,
        links: Vec<StreamLink>,
        fault: Option<OutputFault>,
        opening: Duration,
        time: Duration,
        openings: u32,
        nodes: Option<SoundNodes>,
    }

    type Shelf = Rc<RefCell<Bench>>;
    type Opener = Box<dyn FnMut(RenderPorts, StreamLink) -> Result<(), OutputFault>>;
    type Lister = Box<dyn FnMut() -> Option<SoundNodes>>;

    fn bench() -> (Supervisor<(), Opener, Lister>, Receiver<Event>, Shelf) {
        let shelf = Shelf::default();
        let shared = Arc::new(Shared::default());
        let (events, receiver) = mpsc::channel();
        let slots = Rc::clone(&shelf);
        let open: Opener = Box::new(move |ports, link| {
            let mut bench = slots.borrow_mut();
            let opening = bench.opening;
            bench.time += opening;
            bench.openings += 1;
            if let Some(fault) = bench.fault {
                return Err(fault);
            }
            let shared = Arc::clone(&link.shared);
            bench.renderers.push(Renderer::new(ports, shared, RATE, 2)?);
            bench.links.push(link);
            Ok(())
        });
        let listed = Rc::clone(&shelf);
        let nodes: Lister = Box::new(move || listed.borrow().nodes.clone());
        let supervisor = Supervisor::new(open, nodes, events, shared);
        (supervisor, receiver, shelf)
    }

    fn fill(shelf: &Shelf, frames: usize) {
        if let Some(renderer) = shelf.borrow_mut().renderers.last_mut() {
            renderer.fill(
                &mut vec![0.0; frames * 2],
                Some(Duration::from_micros(1_500)),
            );
        }
    }

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_lost_device_is_reported_then_reopened_with_the_same_settings() {
        let (mut supervisor, receiver, shelf) = bench();
        let shared = Arc::clone(&supervisor.shared);
        assert_eq!(shared.report().output.state, OutputState::Closed);
        supervisor.command(AudioCommand::SetQuality(AudioQuality::Classic), ms(0));
        supervisor.command(AudioCommand::SetMasterVolume(MasterVolume::MUTE), ms(0));
        supervisor.step(|| ms(0));
        fill(&shelf, 512);
        let live = shared.report();
        assert_eq!(live.output.state, OutputState::Live);
        assert_eq!(live.output.latency_us, Ok(1_500));
        assert_eq!(live.output.load, Err(MeasureGap::FirstWindow));
        assert_eq!(live.metrics.map(|m| m.quality), Some(AudioQuality::Classic));

        shelf.borrow().links[0].on_error(ErrorKind::DeviceNotAvailable);
        let Ok(Event::Stream { generation, kind }) = receiver.try_recv() else {
            unreachable!("a stream error must reach the supervisor");
        };
        shelf.borrow_mut().fault = Some(OutputFault::NoDevice);
        supervisor.stream_event(generation, kind, ms(100));
        fill(&shelf, 512);
        let down = shared.report();
        assert_eq!(
            down.output.state,
            OutputState::Down(OutputFault::DeviceUnavailable)
        );
        assert_eq!(down.metrics, None);
        assert_eq!(down.output.load, Err(MeasureGap::OutputClosed));

        supervisor.step(|| ms(349));
        assert_eq!(supervisor.next_wake(ms(349)), ms(1));
        supervisor.step(|| ms(350));
        assert_eq!(
            shared.report().output.state,
            OutputState::Down(OutputFault::NoDevice)
        );
        assert_eq!(supervisor.next_wake(ms(350)), ms(500));
        shelf.borrow_mut().fault = None;
        supervisor.step(|| ms(850));
        fill(&shelf, 512);
        let restored = shared.report();
        assert_eq!(restored.output.state, OutputState::Live);
        assert_eq!(restored.master_volume, Some(MasterVolume::MUTE));
        assert_eq!(
            restored.metrics.map(|m| (m.quality, m.frames_rendered)),
            Some((AudioQuality::Classic, 512))
        );
    }

    #[test]
    fn the_stall_and_retry_delays_start_when_the_opening_ends() {
        let (mut supervisor, _receiver, shelf) = bench();
        shelf.borrow_mut().opening = ms(2_100);
        let clock = || shelf.borrow().time;
        supervisor.step(clock);
        assert_eq!(clock(), ms(2_100));
        for waited in [0, 300, 1_999] {
            supervisor.step(|| ms(2_100 + waited));
            assert_eq!(supervisor.recovery.state(), OutputState::Live, "{waited}");
        }
        assert_eq!(shelf.borrow().renderers.len(), 1);
        supervisor.step(|| ms(4_100));
        let stalled = OutputState::Down(OutputFault::Stalled);
        assert_eq!(supervisor.recovery.state(), stalled);

        let (mut supervisor, _receiver, shelf) = bench();
        shelf.borrow_mut().opening = ms(2_100);
        shelf.borrow_mut().fault = Some(OutputFault::DeviceBusy);
        supervisor.step(|| shelf.borrow().time);
        assert_eq!(supervisor.next_wake(ms(2_100)), ms(250));
    }

    fn nodes(names: &[&str]) -> SoundNodes {
        names.iter().map(OsString::from).collect()
    }

    #[test]
    fn an_absent_device_is_opened_again_only_when_the_sound_nodes_change() {
        let (mut supervisor, _receiver, shelf) = bench();
        shelf.borrow_mut().nodes = Some(nodes(&["controlC0"]));
        shelf.borrow_mut().fault = Some(OutputFault::DeviceUnavailable);
        for second in 0..60 {
            supervisor.step(|| ms(second * 1_000));
        }
        assert_eq!(shelf.borrow().openings, 1);
        let down = OutputState::Down(OutputFault::DeviceUnavailable);
        assert_eq!(supervisor.shared.report().output.state, down);
        assert!(supervisor.next_wake(ms(60_000)) <= ms(8_000));
        shelf.borrow_mut().nodes = Some(nodes(&["controlC0", "pcmC1D0p"]));
        shelf.borrow_mut().fault = None;
        supervisor.step(|| ms(68_000));
        assert_eq!(shelf.borrow().openings, 2);
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
    }

    #[test]
    fn a_sound_command_asks_an_absent_device_again_after_ten_seconds() {
        let (mut supervisor, _receiver, shelf) = bench();
        shelf.borrow_mut().nodes = Some(nodes(&[]));
        shelf.borrow_mut().fault = Some(OutputFault::NoDevice);
        let mute = AudioCommand::SetMasterVolume(MasterVolume::MUTE);
        supervisor.step(|| ms(0));
        for (second, openings) in [(1, 1), (9, 1), (12, 1), (20, 1), (28, 1)] {
            supervisor.step(|| ms(second * 1_000));
            assert_eq!(shelf.borrow().openings, openings, "{second} s");
            if second < 10 {
                supervisor.command(mute.clone(), ms(second * 1_000));
            }
        }
        supervisor.command(mute, ms(29_000));
        supervisor.step(|| ms(36_000));
        assert_eq!(shelf.borrow().openings, 2);
    }

    #[test]
    fn a_device_that_is_busy_lost_or_unlisted_is_always_tried_again() {
        for (fault, listed) in [
            (OutputFault::DeviceBusy, Some(nodes(&["controlC0"]))),
            (OutputFault::StreamFailed, Some(nodes(&[]))),
            (OutputFault::DeviceUnavailable, None),
        ] {
            let (mut supervisor, _receiver, shelf) = bench();
            shelf.borrow_mut().nodes = listed;
            shelf.borrow_mut().fault = Some(fault);
            for step in 0..4 {
                supervisor.step(|| ms(step * 1_000));
            }
            assert_eq!(shelf.borrow().openings, 4, "{fault:?}");
        }
        let (mut supervisor, _receiver, shelf) = bench();
        shelf.borrow_mut().nodes = Some(nodes(&["controlC0"]));
        supervisor.step(|| ms(0));
        supervisor.stream_event(1, ErrorKind::DeviceNotAvailable, ms(500));
        supervisor.step(|| ms(1_000));
        assert_eq!(shelf.borrow().openings, 2);
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
    }

    #[test]
    fn a_lost_device_leaves_no_command_to_send_again_before_it_returns() {
        let (mut supervisor, _events, _shelf) = bench();
        supervisor.step(|| ms(0));
        for _ in 0..=COMMAND_SLOTS {
            supervisor.command(AudioCommand::StopAll, ms(0));
        }
        supervisor.step(|| ms(0));
        assert_eq!(supervisor.next_wake(ms(0)), RESEND);
        supervisor.fail(OutputFault::DeviceUnavailable, ms(0));
        assert_eq!(supervisor.next_wake(ms(0)), ms(250));
    }

    #[test]
    fn a_stream_without_callbacks_is_rebuilt() {
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        fill(&shelf, 512);
        supervisor.step(|| ms(1_000));
        supervisor.step(|| ms(2_999));
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
        supervisor.step(|| ms(3_000));
        assert_eq!(
            supervisor.shared.report().output.state,
            OutputState::Down(OutputFault::Stalled)
        );
        supervisor.step(|| ms(3_250));
        assert_eq!(shelf.borrow().renderers.len(), 2);
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
    }

    #[test]
    fn errors_from_a_replaced_stream_are_ignored_and_notices_keep_it_live() {
        let (mut supervisor, receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        supervisor.stream_event(0, ErrorKind::DeviceNotAvailable, ms(1));
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
        supervisor.stream_event(1, ErrorKind::DeviceChanged, ms(1));
        let report = supervisor.shared.report();
        assert_eq!(report.output.state, OutputState::Live);
        assert_eq!(report.output.notice, Some(OutputNotice::Rerouted));
        shelf.borrow().links[0].on_error(ErrorKind::Xrun);
        assert!(receiver.try_recv().is_err());
        assert_eq!(supervisor.shared.xruns.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_callback_of_any_size_is_filled_in_whole() {
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        let mut rendered = 0;
        for frames in [1, 255, 256, 257, 5_000] {
            let mut data = vec![9.0; frames * 2];
            shelf.borrow_mut().renderers[0].fill(&mut data, None);
            assert!(data.iter().all(|s| s.to_bits() == 0));
            rendered += frames as u64;
            assert_eq!(supervisor.shared.frames(), rendered);
        }
        let report = supervisor.shared.report();
        assert_eq!(report.output.latency_us, Err(MeasureGap::NoTimestamp));
    }

    #[test]
    fn a_full_command_queue_keeps_the_commands_in_order() {
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        for step in 0..=MasterVolume::MAX_STEP {
            if let Some(volume) = MasterVolume::from_step(step) {
                supervisor.command(AudioCommand::SetMasterVolume(volume), ms(0));
            }
        }
        while !supervisor.pending.is_empty() {
            supervisor.step(|| ms(1));
            assert!(!supervisor.next_wake(ms(1)).is_zero());
            fill(&shelf, 16);
        }
        let report = supervisor.shared.report();
        assert_eq!(report.master_volume, Some(MasterVolume::FULL));
    }

    #[test]
    fn a_replaced_sequence_is_freed_by_the_supervisor() -> Result<(), String> {
        let empty = || -> Result<Arc<PreparedSequence>, String> {
            let mut header = b"SEQ1".to_vec();
            header.resize(32, 0);
            let sequence = PreparedSequence::from_bytes(header);
            sequence.map(Arc::new).ok_or(String::from("refused header"))
        };
        let (mut supervisor, _receiver, shelf) = bench();
        let first = empty()?;
        let watch = Arc::downgrade(&first);
        supervisor.step(|| ms(0));
        supervisor.command(AudioCommand::Play(first), ms(0));
        supervisor.command(AudioCommand::Play(empty()?), ms(0));
        supervisor.step(|| ms(1));
        fill(&shelf, 16);
        assert_eq!(watch.strong_count(), 1);
        supervisor.step(|| ms(2));
        assert_eq!(watch.strong_count(), 0);
        Ok(())
    }

    fn silence_on(player: u8) -> Option<Arc<PreparedSequence>> {
        let parts = SequenceParts {
            summary: Summary {
                player,
                ..Summary::default()
            },
            bytecode: &[0x80, 0xFF, 0x7F, 0xFF],
            ..SequenceParts::default()
        };
        PreparedSequence::encode(&parts).map(Arc::new)
    }

    #[test]
    fn a_reopened_device_plays_the_music_again_without_the_effect_that_ended() -> Result<(), String>
    {
        let sequence = |player, bytecode| {
            let parts = SequenceParts {
                summary: Summary {
                    player,
                    ..Summary::default()
                },
                bytecode,
                ..SequenceParts::default()
            };
            let sequence = PreparedSequence::encode(&parts).ok_or("refused sequence")?;
            Ok::<_, String>(AudioCommand::Play(Arc::new(sequence)))
        };
        let theme = sequence(0, &[0x80, 0xFF, 0x7F, 0xFF])?;
        let effect = sequence(9, &[0x80, 4, 0xFF])?;
        let (mut supervisor, _receiver, shelf) = bench();
        let players = |shared: &Shared| shared.report().metrics.map(|m| m.sequence_players);
        supervisor.step(|| ms(0));
        supervisor.command(theme, ms(0));
        supervisor.command(effect.clone(), ms(0));
        supervisor.step(|| ms(0));
        fill(&shelf, 48_000);
        assert_eq!(players(&supervisor.shared), Some(1));
        supervisor.fail(OutputFault::DeviceUnavailable, ms(1_000));
        supervisor.step(|| ms(1_250));
        supervisor.step(|| ms(1_250));
        fill(&shelf, 16);
        assert_eq!(players(&supervisor.shared), Some(1));
        supervisor.command(effect, ms(1_300));
        supervisor.step(|| ms(1_300));
        supervisor.fail(OutputFault::DeviceUnavailable, ms(1_300));
        supervisor.step(|| ms(1_800));
        supervisor.step(|| ms(1_800));
        fill(&shelf, 16);
        assert_eq!(players(&supervisor.shared), Some(1 | 1 << 9));
        Ok(())
    }

    #[test]
    fn an_effect_that_ended_before_a_later_command_is_not_played_again() -> Result<(), String> {
        let effect = |player| {
            let parts = SequenceParts {
                summary: Summary {
                    player,
                    ..Summary::default()
                },
                bytecode: &[0x80, 4, 0xFF],
                ..SequenceParts::default()
            };
            PreparedSequence::encode(&parts).map(|s| AudioCommand::Play(Arc::new(s)))
        };
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        supervisor.command(effect(9).ok_or("refused sequence")?, ms(0));
        supervisor.step(|| ms(0));
        fill(&shelf, 48_000);
        let mute = AudioCommand::SetMasterVolume(MasterVolume::MUTE);
        supervisor.command(mute, ms(1_000));
        supervisor.fail(OutputFault::DeviceUnavailable, ms(1_000));
        supervisor.step(|| ms(1_250));
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
        assert_eq!(supervisor.shared.report().metrics, None);
        supervisor.step(|| ms(1_250));
        fill(&shelf, 16);
        let players = supervisor.shared.report().metrics;
        assert_eq!(players.map(|m| m.sequence_players), Some(0));
        Ok(())
    }

    fn stream_on(player: u8) -> Option<Arc<PreparedStream>> {
        let head = StreamHead {
            stream_id: 0,
            period: 736,
            volume: 127,
            priority: 64,
            player,
            format: WaveFormat::Pcm8,
            voices: [Some(12 + player), None],
            len: 8,
            loop_start: Some(0),
        };
        PreparedStream::encode(&head, &[vec![0; 8]]).map(Arc::new)
    }

    #[test]
    fn sounds_that_end_together_wait_for_the_supervisor_and_are_freed_by_it() -> Result<(), String>
    {
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(|| ms(0));
        let mut sequences: Vec<Weak<PreparedSequence>> = Vec::new();
        for player in 0..16 {
            let sequence = silence_on(player).ok_or("refused sequence")?;
            sequences.push(Arc::downgrade(&sequence));
            supervisor.command(AudioCommand::Play(sequence), ms(0));
        }
        let mut streams: Vec<Weak<PreparedStream>> = Vec::new();
        for player in 0..4 {
            let stream = stream_on(player).ok_or("refused stream")?;
            streams.push(Arc::downgrade(&stream));
            supervisor.command(AudioCommand::PlayStream(stream), ms(0));
        }
        assert!(sequences.len() + streams.len() > RETIRED_SLOTS);
        supervisor.command(AudioCommand::StopAll, ms(0));
        let held = || {
            let sequences = sequences.iter().filter(|s| s.strong_count() > 0);
            sequences.count() + streams.iter().filter(|s| s.strong_count() > 0).count()
        };
        for now in 1..=12 {
            supervisor.step(|| ms(now));
            let before = held();
            fill(&shelf, 4_096);
            assert_eq!(held(), before, "a callback freed a sound");
        }
        supervisor.step(|| ms(13));
        assert_eq!(held(), 0);
        Ok(())
    }
}
