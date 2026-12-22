mod devices;
mod faults;
mod renderer;
mod supervisor;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamConfig};
use playdqmj1_audio::{AudioCommand, OutputFault, OutputState, PlayerReport};

use devices::sound_nodes;
use faults::fault_of;
use renderer::{RenderPorts, Renderer, Shared};
use supervisor::{Event, StreamLink, Supervisor};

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
        let supervisor = Supervisor::new(
            open_stream,
            sound_nodes,
            events.clone(),
            Arc::clone(&shared),
        );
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
