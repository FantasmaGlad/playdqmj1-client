use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TrySendError};
use std::time::{Duration, Instant};

use cpal::ErrorKind;
use playdqmj1_audio::{
    AudioCommand, CommandMemory, OutputFault, OutputState, PlayerReport, Recovery,
};

use super::faults::{StreamEvent, classify};
use super::renderer::{COMMAND_SLOTS, ControlPorts, RenderPorts, Shared, lock, ports};

const WATCH: Duration = Duration::from_millis(250);
const RESEND: Duration = Duration::from_millis(5);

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

pub struct Supervisor<S, F> {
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
    pub fn new(open: F, events: Sender<Event>, shared: Arc<Shared>) -> Self {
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

    pub fn run(mut self, events: &Receiver<Event>) {
        let start = Instant::now();
        let clock = || start.elapsed();
        loop {
            self.step(clock);
            match events.recv_timeout(self.next_wake(clock())) {
                Ok(Event::Command(command)) => self.command(command),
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
            self.reopen(clock);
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
    use std::rc::Rc;
    use std::sync::mpsc;

    use playdqmj1_audio::{AudioQuality, MasterVolume, MeasureGap, OutputNotice, PreparedSequence};

    use super::super::renderer::Renderer;
    use super::*;

    const RATE: u32 = 48_000;

    #[derive(Default)]
    struct Bench {
        renderers: Vec<Renderer>,
        links: Vec<StreamLink>,
        fault: Option<OutputFault>,
        opening: Duration,
        time: Duration,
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
            let opening = bench.opening;
            bench.time += opening;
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
                supervisor.command(AudioCommand::SetMasterVolume(volume));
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
        supervisor.command(AudioCommand::Play(first));
        supervisor.command(AudioCommand::Play(empty()?));
        supervisor.step(|| ms(1));
        fill(&shelf, 16);
        assert_eq!(watch.strong_count(), 1);
        supervisor.step(|| ms(2));
        assert_eq!(watch.strong_count(), 0);
        Ok(())
    }
}
