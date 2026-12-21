use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, StreamConfig};
use playdqmj1_audio::{
    AudioCommand, AudioPlayer, CommandMemory, LoadMeter, MeasureGap, OutputFault, OutputNotice,
    OutputReport, OutputState, PlayerReport, PreparedSequence, Recovery, spread_stereo,
};

const STEREO: usize = 2;
const CHUNK_FRAMES: usize = 256;
const COMMAND_SLOTS: usize = 8;
const RETIRED_SLOTS: usize = COMMAND_SLOTS * 2;
const WATCH: Duration = Duration::from_millis(250);
const RESEND: Duration = Duration::from_millis(5);

#[derive(Debug)]
enum Event {
    Command(AudioCommand),
    Stream { generation: u32, kind: ErrorKind },
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamEvent {
    Notice(OutputNotice),
    Fault(OutputFault),
}

const fn classify(kind: ErrorKind) -> StreamEvent {
    match kind {
        ErrorKind::DeviceChanged => StreamEvent::Notice(OutputNotice::Rerouted),
        ErrorKind::RealtimeDenied => StreamEvent::Notice(OutputNotice::RealtimeDenied),
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
            StreamEvent::Fault(OutputFault::DeviceUnavailable)
        }
        ErrorKind::DeviceBusy => StreamEvent::Fault(OutputFault::DeviceBusy),
        ErrorKind::HostUnavailable => StreamEvent::Fault(OutputFault::HostUnavailable),
        ErrorKind::PermissionDenied => StreamEvent::Fault(OutputFault::PermissionDenied),
        ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => {
            StreamEvent::Fault(OutputFault::UnsupportedConfig)
        }
        _ => StreamEvent::Fault(OutputFault::StreamFailed),
    }
}

fn fault_of(err: &cpal::Error) -> OutputFault {
    match classify(err.kind()) {
        StreamEvent::Fault(fault) => fault,
        StreamEvent::Notice(_) => OutputFault::StreamFailed,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Default)]
struct Shared {
    live: Mutex<PlayerReport>,
    status: Mutex<(OutputState, Option<OutputNotice>)>,
    xruns: AtomicU32,
}

impl Shared {
    fn report(&self) -> PlayerReport {
        let (state, notice) = *lock(&self.status);
        if state != OutputState::Live {
            return PlayerReport {
                output: OutputReport::without_measures(state),
                ..PlayerReport::default()
            };
        }
        let mut report = *lock(&self.live);
        report.output.state = state;
        report.output.notice = notice;
        report
    }

    fn frames(&self) -> u64 {
        lock(&self.live).metrics.map_or(0, |m| m.frames_rendered)
    }
}

struct Ports<C, R> {
    commands: C,
    retired: R,
}

type RetiredSequence = Arc<PreparedSequence>;
type ControlPorts = Ports<SyncSender<AudioCommand>, Receiver<RetiredSequence>>;
type RenderPorts = Ports<Receiver<AudioCommand>, SyncSender<RetiredSequence>>;

fn ports() -> (ControlPorts, RenderPorts) {
    let (commands, inbox) = mpsc::sync_channel(COMMAND_SLOTS);
    let (outbox, retired) = mpsc::sync_channel(RETIRED_SLOTS);
    let render = Ports {
        commands: inbox,
        retired: outbox,
    };
    (Ports { commands, retired }, render)
}

struct Renderer {
    player: AudioPlayer,
    ports: RenderPorts,
    shared: Arc<Shared>,
    load: LoadMeter,
    stereo: [f32; CHUNK_FRAMES * STEREO],
    channels: usize,
}

impl Renderer {
    fn new(
        ports: RenderPorts,
        shared: Arc<Shared>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, OutputFault> {
        let player = AudioPlayer::new(sample_rate);
        if player.sample_rate() != sample_rate {
            return Err(OutputFault::UnsupportedConfig);
        }
        Ok(Self {
            player,
            ports,
            shared,
            load: LoadMeter::new(sample_rate),
            stereo: [0.0; CHUNK_FRAMES * STEREO],
            channels: usize::from(channels).max(1),
        })
    }

    fn fill(&mut self, data: &mut [f32], latency: Option<Duration>) {
        let start = Instant::now();
        while let Ok(command) = self.ports.commands.try_recv() {
            if let Some(retired) = self.player.apply(command) {
                drop(self.ports.retired.try_send(retired));
            }
        }
        for chunk in data.chunks_mut(CHUNK_FRAMES * self.channels) {
            let stereo = &mut self.stereo[..chunk.len() / self.channels * STEREO];
            self.player.render(stereo);
            spread_stereo(stereo, chunk, self.channels);
        }
        self.load
            .record(start.elapsed(), data.len() / self.channels);
        self.publish(latency);
    }

    fn publish(&self, latency: Option<Duration>) {
        let mut report = self.player.report();
        report.output.load = self.load.load();
        report.output.latency_us = latency
            .and_then(|delay| u32::try_from(delay.as_micros()).ok())
            .ok_or(MeasureGap::NoTimestamp);
        if let Ok(mut live) = self.shared.live.try_lock() {
            *live = report;
        }
    }
}

struct StreamLink {
    events: Sender<Event>,
    shared: Arc<Shared>,
    generation: u32,
}

impl StreamLink {
    fn on_error(&self, kind: ErrorKind) {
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

struct Supervisor<S, F> {
    open: F,
    stream: Option<(S, ControlPorts)>,
    events: Sender<Event>,
    shared: Arc<Shared>,
    desired: CommandMemory,
    pending: VecDeque<AudioCommand>,
    recovery: Recovery,
    generation: u32,
}

impl<S, F> Supervisor<S, F>
where
    F: FnMut(RenderPorts, StreamLink) -> Result<S, OutputFault>,
{
    fn new(open: F, events: Sender<Event>, shared: Arc<Shared>) -> Self {
        Self {
            open,
            stream: None,
            events,
            shared,
            desired: CommandMemory::default(),
            pending: VecDeque::new(),
            recovery: Recovery::new(Duration::ZERO),
            generation: 0,
        }
    }

    fn run(mut self, events: &Receiver<Event>) {
        let start = Instant::now();
        loop {
            self.step(start.elapsed());
            match events.recv_timeout(self.next_wake(start.elapsed())) {
                Ok(Event::Command(command)) => self.command(command),
                Ok(Event::Stream { generation, kind }) => {
                    self.stream_event(generation, kind, start.elapsed());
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

    fn step(&mut self, now: Duration) {
        if self.recovery.is_stalled(self.shared.frames(), now) {
            self.fail(OutputFault::Stalled, now);
        }
        if self.recovery.until_retry(now) == Some(Duration::ZERO) {
            self.reopen(now);
        }
        self.forward();
    }

    fn command(&mut self, command: AudioCommand) {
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

    fn fail(&mut self, fault: OutputFault, now: Duration) {
        self.stream = None;
        self.pending.clear();
        self.recovery.failed(fault, now);
        *lock(&self.shared.status) = (self.recovery.state(), None);
    }

    fn reopen(&mut self, now: Duration) {
        let (control, render) = ports();
        self.generation = self.generation.wrapping_add(1);
        *lock(&self.shared.live) = PlayerReport::default();
        let link = StreamLink {
            events: self.events.clone(),
            shared: Arc::clone(&self.shared),
            generation: self.generation,
        };
        match (self.open)(render, link) {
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

#[derive(Debug)]
pub struct AudioOutput {
    events: Sender<Event>,
    shared: Arc<Shared>,
    supervisor: Option<JoinHandle<()>>,
}

impl AudioOutput {
    pub fn open() -> Result<Self, String> {
        let (events, receiver) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let supervisor = Supervisor::new(open_stream, events.clone(), Arc::clone(&shared));
        let handle = thread::Builder::new()
            .name(String::from("audio-output"))
            .spawn(move || supervisor.run(&receiver))
            .map_err(|err| format!("audio thread did not start: {err}"))?;
        Ok(Self {
            events,
            shared,
            supervisor: Some(handle),
        })
    }

    pub fn send(&self, command: AudioCommand) -> bool {
        self.events.send(Event::Command(command)).is_ok()
    }

    pub fn report(&self) -> Option<PlayerReport> {
        let report = self.shared.report();
        (report.output.state != OutputState::Closed).then_some(report)
    }

    pub fn xruns(&self) -> u32 {
        self.shared.xruns.load(Ordering::Relaxed)
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        let stopping = self.events.send(Event::Stop).is_ok();
        if let Some(handle) = self.supervisor.take().filter(|_| stopping)
            && handle.join().is_err()
        {
            eprintln!("audio output thread panicked");
        }
    }
}

fn open_stream(ports: RenderPorts, link: StreamLink) -> Result<cpal::Stream, OutputFault> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or(OutputFault::NoDevice)?;
    let config = f32_config(&device)?;
    let shared = Arc::clone(&link.shared);
    let mut renderer = Renderer::new(ports, shared, config.sample_rate, config.channels)?;
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let at = info.timestamp();
                renderer.fill(data, at.playback.checked_duration_since(at.callback));
            },
            move |err: cpal::Error| link.on_error(err.kind()),
            None,
        )
        .map_err(|err| fault_of(&err))?;
    stream.play().map_err(|err| fault_of(&err))?;
    Ok(stream)
}

fn f32_config(device: &cpal::Device) -> Result<StreamConfig, OutputFault> {
    let default = device
        .default_output_config()
        .map_err(|err| fault_of(&err))?;
    if default.sample_format() == SampleFormat::F32 {
        return Ok(default.config());
    }
    device
        .supported_output_configs()
        .map_err(|err| fault_of(&err))?
        .filter(|range| range.sample_format() == SampleFormat::F32)
        .find_map(cpal::SupportedStreamConfigRange::try_with_standard_sample_rate)
        .map(|supported| supported.config())
        .ok_or(OutputFault::UnsupportedConfig)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use playdqmj1_audio::{AudioQuality, MasterVolume};

    use super::*;

    const RATE: u32 = 48_000;

    #[derive(Default)]
    struct Bench {
        renderers: Vec<Renderer>,
        links: Vec<StreamLink>,
        fault: Option<OutputFault>,
    }

    type Shelf = Rc<RefCell<Bench>>;
    type Opener = Box<dyn FnMut(RenderPorts, StreamLink) -> Result<(), OutputFault>>;

    fn bench() -> (Supervisor<(), Opener>, Receiver<Event>, Shelf) {
        let shelf = Shelf::default();
        let shared = Arc::new(Shared::default());
        let (events, receiver) = mpsc::channel();
        let slots = Rc::clone(&shelf);
        let open: Opener = Box::new(move |ports, link| {
            let mut bench = slots.borrow_mut();
            if let Some(fault) = bench.fault {
                return Err(fault);
            }
            let shared = Arc::clone(&link.shared);
            bench.renderers.push(Renderer::new(ports, shared, RATE, 2)?);
            bench.links.push(link);
            Ok(())
        });
        (Supervisor::new(open, events, shared), receiver, shelf)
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
        supervisor.command(AudioCommand::SetQuality(AudioQuality::Classic));
        supervisor.command(AudioCommand::SetMasterVolume(MasterVolume::MUTE));
        supervisor.step(ms(0));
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

        supervisor.step(ms(349));
        assert_eq!(supervisor.next_wake(ms(349)), ms(1));
        supervisor.step(ms(350));
        assert_eq!(
            shared.report().output.state,
            OutputState::Down(OutputFault::NoDevice)
        );
        assert_eq!(supervisor.next_wake(ms(350)), ms(500));
        shelf.borrow_mut().fault = None;
        supervisor.step(ms(850));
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
    fn a_stream_without_callbacks_is_rebuilt() {
        let (mut supervisor, _receiver, shelf) = bench();
        supervisor.step(ms(0));
        fill(&shelf, 512);
        supervisor.step(ms(1_000));
        supervisor.step(ms(2_999));
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
        supervisor.step(ms(3_000));
        assert_eq!(
            supervisor.shared.report().output.state,
            OutputState::Down(OutputFault::Stalled)
        );
        supervisor.step(ms(3_250));
        assert_eq!(shelf.borrow().renderers.len(), 2);
        assert_eq!(supervisor.recovery.state(), OutputState::Live);
    }

    #[test]
    fn errors_from_a_replaced_stream_are_ignored_and_notices_keep_it_live() {
        let (mut supervisor, receiver, shelf) = bench();
        supervisor.step(ms(0));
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
        supervisor.step(ms(0));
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
        supervisor.step(ms(0));
        for step in 0..=MasterVolume::MAX_STEP {
            if let Some(volume) = MasterVolume::from_step(step) {
                supervisor.command(AudioCommand::SetMasterVolume(volume));
            }
        }
        while !supervisor.pending.is_empty() {
            supervisor.step(ms(1));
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
        supervisor.step(ms(0));
        supervisor.command(AudioCommand::Play(first));
        supervisor.command(AudioCommand::Play(empty()?));
        supervisor.step(ms(1));
        fill(&shelf, 16);
        assert_eq!(watch.strong_count(), 1);
        supervisor.step(ms(2));
        assert_eq!(watch.strong_count(), 0);
        Ok(())
    }

    #[test]
    fn every_backend_error_has_a_class() {
        let faults = [
            (
                ErrorKind::DeviceNotAvailable,
                OutputFault::DeviceUnavailable,
            ),
            (ErrorKind::StreamInvalidated, OutputFault::DeviceUnavailable),
            (ErrorKind::DeviceBusy, OutputFault::DeviceBusy),
            (ErrorKind::HostUnavailable, OutputFault::HostUnavailable),
            (ErrorKind::PermissionDenied, OutputFault::PermissionDenied),
            (ErrorKind::UnsupportedConfig, OutputFault::UnsupportedConfig),
            (ErrorKind::BackendError, OutputFault::StreamFailed),
            (ErrorKind::Other, OutputFault::StreamFailed),
        ];
        for (kind, fault) in faults {
            assert_eq!(classify(kind), StreamEvent::Fault(fault));
        }
    }
}
