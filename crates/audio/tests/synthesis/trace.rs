use std::sync::Arc;

use playdqmj1_audio::PreparedSequence;
use playdqmj1_audio::driver::{Driver, RegisterWrite, Setup};
use playdqmj1_audio::sounds::Sounds;
use playdqmj1_core::nds::digest::sha256;

use crate::archive::{Wave, pack, sbnk_of, sseq, swar};
use crate::extract;

const RECORD_LEN: usize = 12;

#[derive(Debug, PartialEq, Eq)]
pub struct Trace {
    pub writes: usize,
    pub digest: String,
}

#[derive(Debug, Default)]
pub struct Bench {
    driver: Driver,
    sounds: Sounds,
    ticks: u32,
    pub records: Vec<u8>,
}

impl Bench {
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
            self.ticks += 1;
            let (tick, records) = (self.ticks, &mut self.records);
            self.driver.tick(&self.sounds, &mut |write: RegisterWrite| {
                records.extend(tick.to_le_bytes());
                records.extend(write.offset.to_le_bytes());
                records.extend(u16::from(write.size).to_le_bytes());
                records.extend(write.value.to_le_bytes());
            });
        }
    }

    pub const fn driver(&mut self) -> &mut Driver {
        &mut self.driver
    }

    pub fn trace(&self) -> Trace {
        Trace {
            writes: self.records.len() / RECORD_LEN,
            digest: digest(&self.records),
        }
    }
}

pub fn digest(bytes: &[u8]) -> String {
    let start = sha256(bytes).first_chunk().copied().unwrap_or_default();
    format!("{:016x}", u64::from_be_bytes(start))
}

fn number<T: core::str::FromStr>(words: &mut core::str::SplitWhitespace<'_>) -> Result<T, String> {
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
        for line in text.lines().filter(|line| !line.is_empty()) {
            if let Some(expected) = piece.follow(line).map_err(|e| format!("{e}: {line}"))? {
                return Ok((piece.bench.trace(), expected));
            }
        }
        Err(String::from("the expected trace is missing"))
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
            "expect" => {
                return Ok(Some(Trace {
                    writes: number(&mut words)?,
                    digest: words.next().unwrap_or_default().to_owned(),
                }));
            }
            other => return Err(format!("unknown step {other}")),
        }
        Ok(None)
    }

    fn add_wave(&mut self, words: &mut core::str::SplitWhitespace<'_>) -> Result<(), String> {
        let encoding = number(words)?;
        let loops = number::<u8>(words)? != 0;
        let (timer, loop_start) = (number(words)?, number(words)?);
        let length = number::<usize>(words)?;
        self.waves.push(Wave {
            encoding,
            loops,
            sample_rate: 1,
            timer,
            loop_start,
            data: vec![0; (usize::from(loop_start) + length) * 4],
        });
        Ok(())
    }

    fn play(&mut self, words: &mut core::str::SplitWhitespace<'_>) -> Result<(), String> {
        let player = number(words)?;
        let setup = Setup {
            slot: 0,
            voices: number(words)?,
            priority: number(words)?,
        };
        let attenuation = number(words)?;
        let bytecode = hexadecimal(&words.collect::<String>())?;
        let archive = pack(&[sseq(&bytecode), sbnk_of(&self.bank), swar(&self.waves)]);
        let sequence = extract(&archive, 0).map_err(|e| e.to_string())?;
        self.bench.play(player, sequence, setup, attenuation)
    }
}
