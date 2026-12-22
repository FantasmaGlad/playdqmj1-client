use alloc::vec::Vec;

use super::Playheads;
use super::clock::Clock;
use super::playhead::{ONE_SAMPLE, Playhead, Shape};
use crate::driver::{CHANNELS, Channel, Registers};
use crate::sounds::Sounds;

const OUTPUT_SHIFT: u32 = 14;
const BIAS: i32 = 0x200;
const HIGHEST: i32 = 0x3FF;
const FULL_FACTOR: i64 = 128;

#[derive(Debug, Clone, Copy)]
struct Reader {
    head: Playhead,
    left: u64,
    period: u64,
    divider: u32,
    gains: [i64; 2],
    bits: u64,
}

const fn factor(value: u8) -> i64 {
    match value {
        127 => FULL_FACTOR,
        _ => value as i64,
    }
}

impl Reader {
    const fn silent() -> Self {
        Self {
            head: Playhead::silent(),
            left: 1,
            period: 1,
            divider: 0,
            gains: [0; 2],
            bits: 0,
        }
    }

    fn follow(&mut self, index: usize, channel: &Channel, sounds: &Sounds, clock: &Clock) {
        self.period = clock.period(channel);
        if channel.starts() != self.head.starts {
            self.head = Playhead::launch(index, channel, sounds);
            self.left = self.period;
        }
        if !channel.is_open() {
            self.head.shape = Shape::Silent;
        }
        let right = factor(channel.pan());
        let volume = factor(channel.volume());
        self.divider = channel.divider_shift();
        self.gains = [volume * (FULL_FACTOR - right), volume * right];
    }

    fn pass(&mut self, time: u64) {
        if time < self.left {
            self.left -= time;
            return;
        }
        let over = time - self.left;
        self.left = self.period - over % self.period;
        self.enter(1 + (over / self.period).cast_signed());
    }

    fn enter(&mut self, passed: i64) {
        let head = &mut self.head;
        let first = head.step() + 1;
        head.position += passed * ONE_SAMPLE;
        match head.shape {
            Shape::Silent => {}
            Shape::Wave(span) => {
                self.bits += span.bits_entered(first - 1, head.step());
                head.wrap(&span);
            }
            Shape::Square { .. } => head.level = head.shape.enter(head.step()),
            Shape::Noise { .. } => {
                for step in first..=head.step() {
                    head.level = head.shape.enter(step);
                }
            }
        }
    }

    fn sample(&self, samples: &[[u8; 2]]) -> i64 {
        let Shape::Wave(span) = self.head.shape else {
            return i64::from(self.head.level);
        };
        usize::try_from(self.head.step())
            .ok()
            .and_then(|step| samples.get(span.start + step))
            .map_or(0, |sample| i64::from(i16::from_le_bytes(*sample)))
    }

    fn add(&mut self, sounds: &Sounds, first: u64, period: u64, sums: &mut [[i32; 2]]) {
        let samples = self
            .head
            .slot()
            .map_or(&[][..], |slot| sounds.samples(slot));
        let mut wait = first;
        for sum in sums {
            self.pass(wait);
            wait = period;
            let divided = (self.sample(samples) << 4) >> self.divider;
            sum[0] += ((divided * self.gains[0]) >> 10) as i32;
            sum[1] += ((divided * self.gains[1]) >> 10) as i32;
        }
    }

    fn resume(&mut self, head: &Playhead) {
        let passed = (head.position & (ONE_SAMPLE - 1)).unsigned_abs() >> 8;
        self.left = self.period - ((passed * self.period) >> 24);
        self.head.position -= self.head.position & (ONE_SAMPLE - 1);
    }

    const fn head_now(&self) -> Playhead {
        let left = ((self.left << 24) / self.period) << 8;
        let mut head = self.head;
        head.position += ONE_SAMPLE - left.cast_signed();
        head
    }
}

fn quantize(sum: i32) -> i16 {
    (((sum >> OUTPUT_SHIFT) + BIAS).clamp(0, HIGHEST) - BIAS) as i16
}

#[derive(Debug, Clone)]
pub struct ConsoleMixer {
    readers: [Reader; CHANNELS],
    clock: Clock,
    until_sample: u64,
    sums: Vec<[i32; 2]>,
}

impl ConsoleMixer {
    pub fn new(clock: Clock, longest: u64) -> Self {
        let most = longest.div_ceil(clock.console_sample) as usize + 1;
        Self {
            readers: [Reader::silent(); CHANNELS],
            clock,
            until_sample: 0,
            sums: Vec::with_capacity(most),
        }
    }

    pub const fn since_sample(&self) -> u64 {
        self.clock.console_sample - self.until_sample
    }

    pub fn uses(&self, slot: u8) -> bool {
        let mut readers = self.readers.iter();
        readers.any(|reader| reader.head.slot() == Some(slot))
    }

    pub fn take_bits(&mut self) -> u64 {
        let readers = self.readers.iter_mut();
        readers
            .map(|reader| core::mem::take(&mut reader.bits))
            .sum()
    }

    pub fn heads(&self) -> Playheads {
        self.readers.map(|reader| reader.head_now())
    }

    pub fn adopt(&mut self, heads: &Playheads, registers: &Registers, sounds: &Sounds) {
        for (reader, head) in self.readers.iter_mut().zip(heads) {
            reader.head = *head;
        }
        self.follow(registers, sounds);
        for (reader, head) in self.readers.iter_mut().zip(heads) {
            if reader.head.starts == head.starts {
                reader.resume(head);
            }
        }
    }

    pub fn follow(&mut self, registers: &Registers, sounds: &Sounds) {
        let channels = registers.channels();
        for (index, (reader, channel)) in self.readers.iter_mut().zip(channels).enumerate() {
            reader.follow(index, channel, sounds, &self.clock);
        }
    }

    pub const fn skip(&mut self, time: u64) {
        let period = self.clock.console_sample;
        self.until_sample = if time <= self.until_sample {
            self.until_sample - time
        } else {
            period - 1 - (time - self.until_sample - 1) % period
        };
    }

    pub fn mix(&mut self, sounds: &Sounds, time: u64, out: &mut Vec<[i16; 2]>) {
        let period = self.clock.console_sample;
        let first = self.until_sample;
        let count = time.saturating_sub(first).div_ceil(period);
        let rest = match count {
            0 => time,
            _ => time - first - (count - 1) * period,
        };
        self.sums.clear();
        self.sums.resize(count as usize, [0; 2]);
        for reader in self.readers.iter_mut().filter(|r| r.head.is_sounding()) {
            reader.add(sounds, first, period, &mut self.sums);
            reader.pass(rest);
        }
        out.extend(self.sums.iter().map(|sum| sum.map(quantize)));
        self.skip(time);
    }
}
