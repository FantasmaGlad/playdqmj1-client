use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, StreamConfig};
use playdqmj1_audio::{AudioCommand, AudioPlayer, PlayerReport};

const STEREO: usize = 2;

pub struct AudioOutput {
    _stream: cpal::Stream,
    commands: Sender<AudioCommand>,
    report: Arc<Mutex<PlayerReport>>,
    xruns: Arc<AtomicU32>,
}

impl core::fmt::Debug for AudioOutput {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AudioOutput")
            .field("xruns", &self.xruns.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

struct Renderer {
    player: AudioPlayer,
    commands: Receiver<AudioCommand>,
    report: Arc<Mutex<PlayerReport>>,
    stereo: Vec<f32>,
    channels: usize,
}

impl Renderer {
    fn fill(&mut self, data: &mut [f32]) {
        while let Ok(command) = self.commands.try_recv() {
            self.player.apply(command);
        }
        let frames = data.len() / self.channels;
        self.stereo.resize(frames * STEREO, 0.0);
        self.player.render(&mut self.stereo);
        for (out, pair) in data
            .chunks_exact_mut(self.channels)
            .zip(self.stereo.as_chunks::<STEREO>().0)
        {
            if self.channels == 1 {
                out[0] = f32::midpoint(pair[0], pair[1]);
            } else {
                out[..STEREO].copy_from_slice(pair);
                out[STEREO..].fill(0.0);
            }
        }
        if let Ok(mut shared) = self.report.try_lock() {
            *shared = self.player.report();
        }
    }
}

impl AudioOutput {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| String::from("no default audio output device"))?;
        let config = f32_config(&device)?;
        let (commands, receiver) = mpsc::channel();
        let report = Arc::new(Mutex::new(PlayerReport::default()));
        let xruns = Arc::new(AtomicU32::new(0));
        let mut renderer = Renderer {
            player: AudioPlayer::new(config.sample_rate),
            commands: receiver,
            report: Arc::clone(&report),
            stereo: Vec::new(),
            channels: usize::from(config.channels).max(1),
        };
        let counter = Arc::clone(&xruns);
        let stream = device
            .build_output_stream(
                config,
                move |data: &mut [f32], _| renderer.fill(data),
                move |err: cpal::Error| {
                    if err.kind() == ErrorKind::Xrun {
                        counter.fetch_add(1, Ordering::Relaxed);
                    }
                },
                None,
            )
            .map_err(|err| format!("audio stream rejected: {err}"))?;
        stream
            .play()
            .map_err(|err| format!("audio stream did not start: {err}"))?;
        Ok(Self {
            _stream: stream,
            commands,
            report,
            xruns,
        })
    }

    pub fn send(&self, command: AudioCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    pub fn report(&self) -> Option<PlayerReport> {
        self.report.lock().ok().map(|report| *report)
    }

    pub fn xruns(&self) -> u32 {
        self.xruns.load(Ordering::Relaxed)
    }
}

fn f32_config(device: &cpal::Device) -> Result<StreamConfig, String> {
    let default = device
        .default_output_config()
        .map_err(|err| format!("no default output config: {err}"))?;
    if default.sample_format() == SampleFormat::F32 {
        return Ok(default.config());
    }
    device
        .supported_output_configs()
        .map_err(|err| format!("output configs unavailable: {err}"))?
        .filter(|range| range.sample_format() == SampleFormat::F32)
        .find_map(cpal::SupportedStreamConfigRange::try_with_standard_sample_rate)
        .map(|supported| supported.config())
        .ok_or_else(|| String::from("audio output exposes no f32 format"))
}
