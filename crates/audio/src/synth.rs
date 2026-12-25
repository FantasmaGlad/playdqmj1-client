use alloc::sync::Arc;

use crate::driver::{Control, Driver, Registers, Streams, Tally};
use crate::prepared::{PreparedSequence, PreparedStream, Summary};
use crate::quality::AudioQuality;
use crate::render::{Clock, Renderer};
use crate::report::{AudioMetrics, OUTPUT_BITS, OUTPUT_CHANNELS};
use crate::sounds::Sounds;
use crate::timeline::{Moment, Timeline};

const SLOWEST_OUTPUT_HZ: u32 = 8_000;
const FASTEST_OUTPUT_HZ: u32 = 192_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retired {
    Sequence(Arc<PreparedSequence>),
    Stream(Arc<PreparedStream>),
}

#[derive(Debug)]
pub struct Synth {
    sample_rate: u32,
    timeline: Timeline,
    driver: Driver,
    control: Control,
    streams: Streams,
    sounds: Sounds,
    renderer: Renderer,
    followed: u32,
    frames_rendered: u64,
    source_bits: u64,
    before: Tally,
}

impl Synth {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.clamp(SLOWEST_OUTPUT_HZ, FASTEST_OUTPUT_HZ);
        let clock = Clock::new(sample_rate);
        Self {
            sample_rate,
            timeline: Timeline::new(clock),
            driver: Driver::new(),
            control: Control::new(),
            streams: Streams::default(),
            sounds: Sounds::new(),
            renderer: Renderer::new(clock),
            followed: 0,
            frames_rendered: 0,
            source_bits: 0,
            before: Tally::default(),
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub const fn registers(&self) -> &Registers {
        self.driver.registers()
    }

    pub const fn set_quality(&mut self, quality: AudioQuality) {
        self.renderer.set_quality(quality);
    }

    pub fn play(&mut self, sequence: Arc<PreparedSequence>) -> Result<(), Arc<PreparedSequence>> {
        let slot = self
            .sounds
            .insert(Arc::clone(&sequence))
            .ok_or_else(|| Arc::clone(&sequence))?;
        if !self.control.play(&mut self.driver, slot, &sequence) {
            self.sounds.take_sequence_unless(|other| other != slot);
            return Err(sequence);
        }
        Ok(())
    }

    pub fn play_stream(&mut self, stream: &Arc<PreparedStream>) -> bool {
        let Some(slot) = self.sounds.insert_stream(Arc::clone(stream)) else {
            return false;
        };
        let driver = &mut self.driver;
        self.streams.play(driver, slot, stream, &mut |_| ())
    }

    pub fn stop(&mut self, player: u8, frames: u16) {
        self.control.stop(&mut self.driver, player, frames);
    }

    pub fn pause(&mut self, player: u8, paused: bool) {
        self.control.pause(&mut self.driver, player, paused);
    }

    pub fn fade(&mut self, player: u8, volume: u8, frames: u16) {
        self.control.fade(player, volume, frames);
    }

    pub fn stop_stream(&mut self, player: u8, frames: u16) {
        let driver = &mut self.driver;
        self.streams.stop(driver, player, frames, &mut |_| ());
    }

    pub fn fade_stream(&mut self, player: u8, volume: u8, frames: u16) {
        self.streams.fade(player, volume, frames);
    }

    pub const fn halted_sequences(&self) -> u32 {
        self.driver.tally().halted_sequences
    }

    pub fn stop_all(&mut self) {
        let Self {
            sample_rate: _,
            timeline: _,
            driver,
            control,
            streams,
            sounds,
            renderer,
            followed: _,
            frames_rendered: _,
            source_bits: _,
            before,
        } = self;
        *control = Control::new();
        *streams = Streams::default();
        driver.restart();
        renderer.restart(driver.registers(), sounds);
        *before = driver.tally();
    }

    pub fn take_retired(&mut self) -> Option<Retired> {
        if let Some(sequence) = self.take_retired_sequence() {
            return Some(Retired::Sequence(sequence));
        }
        let (streams, renderer) = (&self.streams, &self.renderer);
        let in_use = |slot| streams.uses(slot) || renderer.uses(slot);
        self.sounds.take_stream_unless(in_use).map(Retired::Stream)
    }

    pub fn take_retired_sequence(&mut self) -> Option<Arc<PreparedSequence>> {
        let (driver, renderer) = (&self.driver, &self.renderer);
        let in_use = |slot| driver.uses(slot) || renderer.uses(slot);
        self.sounds.take_sequence_unless(in_use)
    }

    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        let mut out = out;
        while !out.is_empty() {
            match self.timeline.next(out.len()) {
                Moment::Output {
                    frames,
                    until_first,
                } => {
                    let (now, later) = out.split_at_mut(frames);
                    let registers = self.driver.registers();
                    self.renderer
                        .render(registers, &self.sounds, until_first, now);
                    self.frames_rendered += frames as u64;
                    out = later;
                }
                Moment::Event {
                    after,
                    until_frame,
                    game_frame,
                    tick,
                } => {
                    self.renderer.elapse(&self.sounds, after, until_frame);
                    self.reach(game_frame, tick);
                }
            }
        }
        self.source_bits += self.renderer.take_bits();
    }

    fn reach(&mut self, game_frame: bool, tick: bool) {
        if game_frame {
            self.control.frame(&mut self.driver);
            self.streams.frame(&mut self.driver, &mut |_| ());
        }
        if tick {
            self.driver.tick(&self.sounds, &mut |_| ());
        }
        let registers = self.driver.registers();
        if registers.revision() != self.followed {
            self.followed = registers.revision();
            self.renderer.follow(registers, &self.sounds);
        }
    }

    fn newest_sequence(&self) -> Option<Summary> {
        let slot = self.control.newest(&self.driver)?;
        self.sounds.sequence(slot).map(PreparedSequence::summary)
    }

    pub fn metrics(&self) -> AudioMetrics {
        let newest = self.newest_sequence();
        let shown = newest.unwrap_or_default();
        let (now, before) = (self.driver.tally(), self.before);
        let channels = self.driver.registers().channels();
        AudioMetrics {
            active_sseq_id: newest.map(|summary| summary.sequence_id),
            active_sbnk_id: newest.map(|summary| summary.bank_id),
            active_channels: channels.iter().filter(|channel| channel.is_busy()).count(),
            sample_rate: self.sample_rate,
            quality: self.renderer.quality(),
            rejected_waves: shown.rejected_waves,
            rejected_instruments: shown.rejected_instruments,
            missed_notes: now.missed_notes - before.missed_notes,
            missing_waves: now.missing_waves - before.missing_waves,
            lost_notes: now.lost_notes - before.lost_notes,
            stolen_voices: now.stolen_voices - before.stolen_voices,
            sequence_players: self.control.playing(),
            stream_players: self.streams.playing(),
            sequence_priorities: self.control.priorities(),
            stream_priorities: self.streams.priorities(),
            frames_rendered: self.frames_rendered,
            source_bits: self.source_bits,
            output_channels: OUTPUT_CHANNELS,
            output_bits: OUTPUT_BITS,
        }
    }
}
