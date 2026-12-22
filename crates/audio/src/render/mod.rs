mod clock;
mod console;
mod kernel;
mod kernels;
mod limiter;
mod playhead;
mod resampler;
mod smooth;
mod strand;

use alloc::vec;
use alloc::vec::Vec;

pub use clock::Clock;
pub use console::ConsoleMixer;
pub use playhead::Playhead;

use kernels::Kernels;
use resampler::Resampler;
use smooth::{Finish, Smooth};

use crate::driver::{CHANNELS, Registers};
use crate::quality::AudioQuality;
use crate::sounds::Sounds;

pub const LONGEST_RUN: usize = 128;
const CROSSFADES_PER_SECOND: u64 = 100;
pub type Playheads = [Playhead; CHANNELS];

#[derive(Debug, Clone)]
struct Classic {
    mixer: ConsoleMixer,
    resampler: Resampler,
    fresh: Vec<[i16; 2]>,
}

impl Classic {
    fn new(clock: Clock, latency: usize) -> Self {
        let longest = LONGEST_RUN as u64 * clock.output_frame;
        Self {
            mixer: ConsoleMixer::new(clock, longest),
            resampler: Resampler::new(&clock, latency, LONGEST_RUN),
            fresh: Vec::with_capacity((longest / clock.console_sample) as usize + 2),
        }
    }

    fn elapse(&mut self, sounds: &Sounds, time: u64) {
        self.fresh.clear();
        self.mixer.mix(sounds, time, &mut self.fresh);
        self.resampler.push(&self.fresh);
    }

    fn render(&mut self, sounds: &Sounds, time: u64, out: &mut [[f32; 2]]) {
        self.elapse(sounds, time);
        self.resampler.emit(self.mixer.since_sample(), out);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Crossfade {
    to: AudioQuality,
    elapsed: u32,
}

#[derive(Debug, Clone)]
pub struct Renderer {
    clock: Clock,
    kernels: Kernels,
    classic: Classic,
    high: Smooth,
    ultra: Smooth,
    wanted: AudioQuality,
    audible: AudioQuality,
    crossfade: Option<Crossfade>,
    warm_up: u32,
    fade_frames: u32,
    incoming: Vec<[f32; 2]>,
    begun: bool,
    bits: u64,
}

impl Renderer {
    pub fn new(clock: Clock) -> Self {
        let latency = Resampler::latency(&clock);
        let smooth = |finish| Smooth::new(finish, clock, latency, LONGEST_RUN);
        Self {
            clock,
            kernels: Kernels::new(),
            classic: Classic::new(clock, latency),
            high: smooth(Finish::Direct),
            ultra: smooth(Finish::Smoothed),
            wanted: AudioQuality::default(),
            audible: AudioQuality::default(),
            crossfade: None,
            warm_up: latency as u32 * 2,
            fade_frames: (clock.units_per_cycle / CROSSFADES_PER_SECOND) as u32,
            incoming: vec![[0.0; 2]; LONGEST_RUN],
            begun: false,
            bits: 0,
        }
    }

    pub const fn quality(&self) -> AudioQuality {
        self.wanted
    }

    pub const fn set_quality(&mut self, quality: AudioQuality) {
        self.wanted = quality;
        if !self.begun {
            self.audible = quality;
        }
    }

    pub fn take_bits(&mut self) -> u64 {
        core::mem::take(&mut self.bits)
    }

    fn runs(&self, quality: AudioQuality) -> bool {
        self.audible == quality || self.crossfade.is_some_and(|fade| fade.to == quality)
    }

    pub fn uses(&self, slot: u8) -> bool {
        [
            (AudioQuality::Classic, self.classic.mixer.uses(slot)),
            (AudioQuality::High, self.high.uses(slot)),
            (AudioQuality::Ultra, self.ultra.uses(slot)),
        ]
        .into_iter()
        .any(|(quality, used)| used && self.runs(quality))
    }

    pub fn follow(&mut self, registers: &Registers, sounds: &Sounds) {
        self.begun = true;
        if self.runs(AudioQuality::Classic) {
            self.classic.mixer.follow(registers, sounds);
        }
        if self.runs(AudioQuality::High) {
            self.high.follow(registers, sounds);
        }
        if self.runs(AudioQuality::Ultra) {
            self.ultra.follow(registers, sounds);
        }
    }

    pub fn elapse(&mut self, sounds: &Sounds, time: u64, until_frame: u64) {
        if self.runs(AudioQuality::Classic) {
            self.classic.elapse(sounds, time);
        } else {
            self.classic.mixer.skip(time);
        }
        if self.runs(AudioQuality::High) {
            self.high.elapse(&self.kernels, time, until_frame);
        }
        if self.runs(AudioQuality::Ultra) {
            self.ultra.elapse(&self.kernels, time, until_frame);
        }
    }

    pub fn render(
        &mut self,
        registers: &Registers,
        sounds: &Sounds,
        until_frame: u64,
        out: &mut [[f32; 2]],
    ) {
        self.begun = true;
        if self.crossfade.is_none() && self.wanted != self.audible {
            self.prepare(self.wanted, registers, sounds);
        }
        self.run(self.audible, sounds, until_frame, out);
        self.bits += self.take_stage_bits(self.audible);
        let time = until_frame + (out.len() as u64 - 1) * self.clock.output_frame;
        if !self.runs(AudioQuality::Classic) {
            self.classic.mixer.skip(time);
        }
        if let Some(crossfade) = self.crossfade {
            let mut incoming = core::mem::take(&mut self.incoming);
            self.run(
                crossfade.to,
                sounds,
                until_frame,
                &mut incoming[..out.len()],
            );
            self.take_stage_bits(crossfade.to);
            self.blend(crossfade, &incoming, out);
            self.incoming = incoming;
        }
    }

    fn prepare(&mut self, to: AudioQuality, registers: &Registers, sounds: &Sounds) {
        let heads = match self.audible {
            AudioQuality::Classic => self.classic.mixer.heads(),
            AudioQuality::High => self.high.heads(),
            AudioQuality::Ultra => self.ultra.heads(),
        };
        match to {
            AudioQuality::Classic => {
                self.classic.resampler.reset();
                self.classic.mixer.adopt(&heads, registers, sounds);
            }
            AudioQuality::High => self.high.adopt(&heads, registers, sounds),
            AudioQuality::Ultra => self.ultra.adopt(&heads, registers, sounds),
        }
        self.crossfade = Some(Crossfade { to, elapsed: 0 });
    }

    fn run(&mut self, quality: AudioQuality, sounds: &Sounds, lead: u64, out: &mut [[f32; 2]]) {
        match quality {
            AudioQuality::Classic => {
                let time = lead + (out.len() as u64 - 1) * self.clock.output_frame;
                self.classic.render(sounds, time, out);
            }
            AudioQuality::High => self.high.render(&self.kernels, sounds, lead, out),
            AudioQuality::Ultra => self.ultra.render(&self.kernels, sounds, lead, out),
        }
    }

    fn take_stage_bits(&mut self, quality: AudioQuality) -> u64 {
        match quality {
            AudioQuality::Classic => self.classic.mixer.take_bits(),
            AudioQuality::High => self.high.take_bits(),
            AudioQuality::Ultra => self.ultra.take_bits(),
        }
    }

    fn blend(&mut self, crossfade: Crossfade, incoming: &[[f32; 2]], out: &mut [[f32; 2]]) {
        let Crossfade { to, mut elapsed } = crossfade;
        for (frame, incoming) in out.iter_mut().zip(incoming) {
            let faded = elapsed.saturating_sub(self.warm_up);
            if faded < self.fade_frames {
                let share = faded as f32 / self.fade_frames as f32;
                frame[0] += (incoming[0] - frame[0]) * share;
                frame[1] += (incoming[1] - frame[1]) * share;
            } else {
                *frame = *incoming;
            }
            elapsed = elapsed.saturating_add(1);
        }
        let over = elapsed >= self.warm_up + self.fade_frames;
        self.crossfade = (!over).then_some(Crossfade { to, elapsed });
        if over {
            self.audible = to;
        }
    }
}
