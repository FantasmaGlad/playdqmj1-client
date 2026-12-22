use alloc::sync::Arc;

use crate::driver::{Control, Driver, Tally};
use crate::prepared::{PreparedSequence, Summary};
use crate::quality::AudioQuality;
use crate::render::{Clock, Renderer};
use crate::report::{AudioMetrics, OUTPUT_BITS, OUTPUT_CHANNELS};
use crate::sounds::{SEQUENCE_SLOTS, Sounds};
use crate::timeline::{Moment, Timeline};

const SLOWEST_OUTPUT_HZ: u32 = 8_000;
const FASTEST_OUTPUT_HZ: u32 = 192_000;

#[derive(Debug)]
pub struct Synth {
    sample_rate: u32,
    timeline: Timeline,
    driver: Driver,
    control: Control,
    sounds: Sounds,
    renderer: Renderer,
    followed: u32,
    frames_rendered: u64,
    source_bits: u64,
    shown: Option<Summary>,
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
            sounds: Sounds::new(),
            renderer: Renderer::new(clock),
            followed: 0,
            frames_rendered: 0,
            source_bits: 0,
            shown: None,
            before: Tally::default(),
        }
    }

    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub const fn set_quality(&mut self, quality: AudioQuality) {
        self.renderer.set_quality(quality);
    }

    pub fn play(&mut self, sequence: Arc<PreparedSequence>) -> Result<(), Arc<PreparedSequence>> {
        let summary = sequence.summary();
        let slot = self
            .sounds
            .insert(Arc::clone(&sequence))
            .ok_or_else(|| Arc::clone(&sequence))?;
        if !self.control.play(&mut self.driver, slot, &sequence) {
            self.sounds.remove(slot);
            return Err(sequence);
        }
        self.shown = Some(summary);
        Ok(())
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

    pub const fn halted_sequences(&self) -> u32 {
        self.driver.tally().halted_sequences
    }

    pub fn stop_all(&mut self) {
        self.control.stop_all(&mut self.driver);
        self.before = self.driver.tally();
    }

    pub fn take_retired(&mut self) -> Option<Arc<PreparedSequence>> {
        let slot = (0..SEQUENCE_SLOTS as u8).find(|&slot| {
            self.sounds.sequence(slot).is_some()
                && !self.driver.uses(slot)
                && !self.renderer.uses(slot)
        })?;
        self.sounds.remove(slot)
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

    pub fn metrics(&self) -> AudioMetrics {
        let shown = self.shown.unwrap_or_default();
        let (now, before) = (self.driver.tally(), self.before);
        let channels = self.driver.registers().channels();
        AudioMetrics {
            active_sseq_id: self.shown.map(|summary| summary.sequence_id),
            active_sbnk_id: self.shown.map(|summary| summary.bank_id),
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
            frames_rendered: self.frames_rendered,
            source_bits: self.source_bits,
            output_channels: OUTPUT_CHANNELS,
            output_bits: OUTPUT_BITS,
        }
    }
}
