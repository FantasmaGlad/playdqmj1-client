use std::sync::Arc;

use playdqmj1_audio::driver::clock::TICK_CYCLES;
use playdqmj1_audio::driver::{Control, Driver, RegisterWrite, Setup, Streams};
use playdqmj1_audio::render::{Clock, ConsoleMixer};
use playdqmj1_audio::sounds::Sounds;
use playdqmj1_audio::{PreparedSequence, PreparedStream};
use playdqmj1_core::nds::digest::sha256;

use crate::archive::{Place, Wave, pack, sbnk_of, sseq, swar};
use crate::extract;

const RECORD_LEN: usize = 12;

#[derive(Debug, PartialEq, Eq)]
pub struct Trace {
    pub writes: usize,
    pub digest: String,
}

impl Trace {
    pub fn read(words: &mut Words<'_>) -> Result<Self, String> {
        Ok(Self {
            writes: number(words)?,
            digest: words.next().unwrap_or_default().to_owned(),
        })
    }
}

#[derive(Debug, Default)]
struct Recorder {
    ticks: u32,
    records: Vec<u8>,
}

impl Recorder {
    fn probe(&mut self) -> impl FnMut(RegisterWrite) {
        |write: RegisterWrite| {
            self.records.extend(self.ticks.to_le_bytes());
            self.records.extend(write.offset.to_le_bytes());
            self.records.extend(u16::from(write.size).to_le_bytes());
            self.records.extend(write.value.to_le_bytes());
        }
    }
}

#[derive(Debug, Default)]
pub struct Bench {
    driver: Driver,
    streams: Streams,
    sounds: Sounds,
    recorder: Recorder,
    stream: Option<Stream>,
}

#[derive(Debug)]
struct Stream {
    mixer: ConsoleMixer,
    tick: u64,
    samples: Vec<[i16; 2]>,
}

impl Bench {
    pub fn with_stream(units_per_cycle: u32) -> Self {
        let tick = u64::from(TICK_CYCLES) * u64::from(units_per_cycle);
        Self {
            stream: Some(Stream {
                mixer: ConsoleMixer::new(Clock::new(units_per_cycle), tick),
                tick,
                samples: Vec::new(),
            }),
            ..Self::default()
        }
    }

    pub fn play(
        &mut self,
        player: usize,
        sequence: PreparedSequence,
        setup: Setup,
        attenuation: i16,
    ) -> Result<(), String> {
        let sequence = Arc::new(sequence);
        let slot = self.sounds.insert(Arc::clone(&sequence));
        let setup = Setup {
            slot: slot.ok_or("every sound slot is taken")?,
            ..setup
        };
        self.driver.prepare(player, setup, &sequence);
        self.driver.attenuate(player, attenuation);
        self.driver.start(player);
        Ok(())
    }

    pub fn advance(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.recorder.ticks += 1;
            self.driver.tick(&self.sounds, &mut self.recorder.probe());
            if let Some(stream) = &mut self.stream {
                stream.mixer.follow(self.driver.registers(), &self.sounds);
                let samples = &mut stream.samples;
                stream.mixer.mix(&self.sounds, stream.tick, samples);
            }
        }
    }

    pub fn console_stream(&self) -> &[[i16; 2]] {
        self.stream.as_ref().map_or(&[], |stream| &stream.samples)
    }

    fn stream_trace(&self) -> Trace {
        let samples = self.console_stream().iter();
        let bytes: Vec<u8> = samples.flatten().flat_map(|v| v.to_le_bytes()).collect();
        Trace {
            writes: bytes.len() / 4,
            digest: digest(&bytes),
        }
    }

    pub fn records(&self) -> &[u8] {
        &self.recorder.records
    }

    pub const fn driver(&mut self) -> &mut Driver {
        &mut self.driver
    }

    pub fn request(&mut self, control: &mut Control, sequence: PreparedSequence) -> bool {
        let in_use = |slot| self.driver.uses(slot);
        while self.sounds.take_sequence_unless(in_use).is_some() {}
        let sequence = Arc::new(sequence);
        let slot = self.sounds.insert(Arc::clone(&sequence));
        slot.is_some_and(|slot| control.play(&mut self.driver, slot, &sequence))
    }

    pub fn request_stream(&mut self, stream: PreparedStream) -> bool {
        let in_use = |slot| self.streams.uses(slot);
        while self.sounds.take_stream_unless(in_use).is_some() {}
        let stream = Arc::new(stream);
        let (driver, probe) = (&mut self.driver, &mut self.recorder.probe());
        let slot = self.sounds.insert_stream(Arc::clone(&stream));
        slot.is_some_and(|slot| self.streams.play(driver, slot, &stream, probe))
    }

    pub fn stop_stream(&mut self, player: u8, frames: u16) {
        let probe = &mut self.recorder.probe();
        self.streams.stop(&mut self.driver, player, frames, probe);
    }

    pub fn fade_stream(&mut self, player: u8, volume: u8, frames: u16) {
        self.streams.fade(player, volume, frames);
    }

    pub fn frame(&mut self, control: &mut Control) {
        control.frame(&mut self.driver);
        self.streams
            .frame(&mut self.driver, &mut self.recorder.probe());
    }

    pub fn trace(&self) -> Trace {
        Trace {
            writes: self.records().len() / RECORD_LEN,
            digest: digest(self.records()),
        }
    }
}

pub fn digest(bytes: &[u8]) -> String {
    let start = sha256(bytes).first_chunk().copied().unwrap_or_default();
    format!("{:016x}", u64::from_be_bytes(start))
}

pub type Words<'a> = core::str::SplitWhitespace<'a>;

pub fn number<T: core::str::FromStr>(words: &mut Words<'_>) -> Result<T, String> {
    let word = words.next().ok_or("a number is missing")?;
    word.parse().map_err(|_| format!("{word} is not a number"))
}

fn hexadecimal(text: &str) -> Result<Vec<u8>, String> {
    let digits: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    digits
        .chunks(2)
        .map(|pair| {
            let pair: String = pair.iter().collect();
            u8::from_str_radix(&pair, 16).map_err(|e| format!("{pair}: {e}"))
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct Piece {
    pub bench: Bench,
    bank: Vec<u8>,
    waves: Vec<Wave>,
}

impl Piece {
    pub fn run(text: &str) -> Result<(Trace, Trace), String> {
        let mut piece = Self::default();
        let expected = piece.play_until(text, "expect")?;
        Ok((piece.bench.trace(), expected))
    }

    pub fn stream(text: &str, units_per_cycle: u32) -> Result<(Trace, Trace), String> {
        let mut piece = Self {
            bench: Bench::with_stream(units_per_cycle),
            ..Self::default()
        };
        let expected = piece.play_until(text, "stream")?;
        Ok((piece.bench.stream_trace(), expected))
    }

    fn play_until(&mut self, text: &str, reference: &str) -> Result<Trace, String> {
        for line in text.lines().filter(|line| !line.is_empty()) {
            let expected = self.follow(line).map_err(|e| format!("{e}: {line}"))?;
            if let Some(expected) = expected.filter(|_| line.starts_with(reference)) {
                return Ok(expected);
            }
        }
        Err(format!("the {reference} line is missing"))
    }

    pub fn follow(&mut self, line: &str) -> Result<Option<Trace>, String> {
        let mut words = line.split_whitespace();
        let driver = self.bench.driver();
        match words.next().unwrap_or_default() {
            "bank" => self.bank = hexadecimal(&words.collect::<String>())?,
            "wave" => self.add_wave(&mut words)?,
            "play" => self.play(&mut words)?,
            "advance" => self.bench.advance(number(&mut words)?),
            "stop" => driver.stop(number(&mut words)?),
            "pause" => driver.pause(number(&mut words)?, number::<u8>(&mut words)? != 0),
            "attenuate" => driver.attenuate(number(&mut words)?, number(&mut words)?),
            "expect" | "stream" => return Trace::read(&mut words).map(Some),
            other => return Err(format!("unknown step {other}")),
        }
        Ok(None)
    }

    fn add_wave(&mut self, words: &mut Words<'_>) -> Result<(), String> {
        let encoding = number(words)?;
        let loops = number::<u8>(words)? != 0;
        let (timer, loop_start) = (number(words)?, number(words)?);
        let length = number::<usize>(words)?;
        let mut data = hexadecimal(words.next().unwrap_or_default())?;
        data.resize((usize::from(loop_start) + length) * 4, 0);
        self.waves.push(Wave {
            encoding,
            loops,
            timer,
            loop_start,
            data,
        });
        Ok(())
    }

    fn play(&mut self, words: &mut Words<'_>) -> Result<(), String> {
        let player = number(words)?;
        let setup = Setup {
            slot: 0,
            voices: number(words)?,
            priority: number(words)?,
        };
        let attenuation = number(words)?;
        let sequence = self.sequence(words, Place::default())?;
        self.bench.play(player, sequence, setup, attenuation)
    }

    pub fn sequence(
        &self,
        words: &mut Words<'_>,
        place: Place,
    ) -> Result<PreparedSequence, String> {
        let bytecode = hexadecimal(&words.collect::<String>())?;
        let files = [sseq(&bytecode), sbnk_of(&self.bank), swar(&self.waves)];
        extract(&pack(&files, place), 0).map_err(|e| e.to_string())
    }
}
