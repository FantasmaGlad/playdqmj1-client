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
        self.classic.mixer.take_bits()
    }

    fn runs(&self, quality: AudioQuality) -> bool {
        self.audible == quality || self.crossfade.is_some_and(|fade| fade.to == quality)
    }

    pub fn uses(&self, slot: u8) -> bool {
        self.classic.mixer.uses(slot)
            || self.runs(AudioQuality::High) && self.high.uses(slot)
            || self.runs(AudioQuality::Ultra) && self.ultra.uses(slot)
    }

    pub fn follow(&mut self, registers: &Registers, sounds: &Sounds) {
        self.begun = true;
        self.classic.mixer.follow(registers, sounds);
        if self.runs(AudioQuality::High) {
            self.high.follow(registers, sounds);
        }
        if self.runs(AudioQuality::Ultra) {
            self.ultra.follow(registers, sounds);
        }
    }

    pub fn restart(&mut self, registers: &Registers, sounds: &Sounds) {
        let Self {
            clock: _,
            kernels: _,
            classic,
            high,
            ultra,
            wanted,
            audible,
            crossfade,
            warm_up: _,
            fade_frames: _,
            incoming: _,
            begun,
        } = self;
        let Classic {
            mixer,
            resampler,
            fresh: _,
        } = classic;
        mixer.follow(registers, sounds);
        resampler.reset();
        let heads = mixer.heads();
        high.adopt(&heads, registers, sounds);
        ultra.adopt(&heads, registers, sounds);
        *audible = *wanted;
        *crossfade = None;
        *begun = false;
    }

    pub fn elapse(&mut self, sounds: &Sounds, time: u64, until_frame: u64) {
        if self.runs(AudioQuality::Classic) {
            self.classic.elapse(sounds, time);
        } else {
            self.classic.mixer.pass(time);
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
        if !self.runs(AudioQuality::Classic) {
            let time = until_frame + (out.len() as u64 - 1) * self.clock.output_frame;
            self.classic.mixer.pass(time);
        }
        if let Some(crossfade) = self.crossfade {
            let mut incoming = core::mem::take(&mut self.incoming);
            self.run(
                crossfade.to,
                sounds,
                until_frame,
                &mut incoming[..out.len()],
            );
            self.blend(crossfade, &incoming, out);
            self.incoming = incoming;
        }
    }

    fn prepare(&mut self, to: AudioQuality, registers: &Registers, sounds: &Sounds) {
        let heads = self.classic.mixer.heads();
        match to {
            AudioQuality::Classic => self.classic.resampler.reset(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Moment, Timeline};

    #[test]
    fn a_second_of_the_console_fits_in_the_room_taken_at_the_start() {
        for rate in [8_000, 22_050, 32_000, 44_100, 48_000, 96_000, 192_000] {
            let clock = Clock::new(rate);
            let mut classic = Classic::new(clock, Resampler::latency(&clock));
            let room = |classic: &Classic| {
                let fresh = classic.fresh.capacity();
                [fresh, classic.mixer.room(), classic.resampler.room()]
            };
            let (taken, sounds) = (room(&classic), Sounds::new());
            let mut timeline = Timeline::new(clock);
            let mut out = [[0.0; 2]; LONGEST_RUN];
            let mut left = rate as usize;
            while left > 0 {
                match timeline.next(left) {
                    Moment::Output {
                        frames,
                        until_first,
                    } => {
                        let time = until_first + (frames as u64 - 1) * clock.output_frame;
                        classic.render(&sounds, time, &mut out[..frames]);
                        left -= frames;
                    }
                    Moment::Event { after, .. } => classic.elapse(&sounds, after),
                }
            }
            assert_eq!(room(&classic), taken, "{rate}");
        }
    }
}
