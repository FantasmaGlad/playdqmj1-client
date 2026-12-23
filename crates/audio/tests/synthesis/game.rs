use playdqmj1_audio::driver::Control;
use playdqmj1_audio::driver::clock::{FRAME_CYCLES, TICK_CYCLES};

use crate::archive::{Place, StreamPlace, Strm, stream_archive};
use crate::trace::{Piece, Trace, Words, number};
use crate::{ADPCM, PCM16, extract_first_stream};

const BANK: &str = include_str!("bank.txt");
pub const STREAM_VOICES: [&[u8]; 4] = [&[12, 13], &[14], &[15], &[12]];

#[derive(Debug, Default)]
pub struct Game {
    piece: Piece,
    control: Control,
    until_frame: u32,
    until_tick: u32,
}

impl Game {
    pub fn run(steps: &str) -> Result<(Trace, Trace), String> {
        let mut game = Self::default();
        for line in BANK.lines() {
            game.piece.follow(line)?;
        }
        for line in steps.lines() {
            if let Some(expected) = game.follow(line).map_err(|e| format!("{e}: {line}"))? {
                return Ok((game.piece.bench.trace(), expected));
            }
        }
        Err(String::from("the expected trace is missing"))
    }

    fn follow(&mut self, line: &str) -> Result<Option<Trace>, String> {
        let mut words = line.split_whitespace();
        let verb = words.next().unwrap_or_default();
        let words = &mut words;
        let driver = self.piece.bench.driver();
        match verb {
            "play" => self.play(words)?,
            "stop" => self.control.stop(driver, number(words)?, number(words)?),
            "pause" => {
                let player = number(words)?;
                self.control
                    .pause(driver, player, number::<u8>(words)? != 0);
            }
            "fade" => self
                .control
                .fade(number(words)?, number(words)?, number(words)?),
            "stream" => self.stream(words)?,
            "stop_stream" => {
                let bench = &mut self.piece.bench;
                bench.stop_stream(number(words)?, number(words)?);
            }
            "fade_stream" => {
                let bench = &mut self.piece.bench;
                bench.fade_stream(number(words)?, number(words)?, number(words)?);
            }
            "run" => self.run_frames(number(words)?),
            "expect" => return Trace::read(words).map(Some),
            other => return Err(format!("unknown request {other}")),
        }
        Ok(None)
    }

    fn play(&mut self, words: &mut Words<'_>) -> Result<(), String> {
        let place = Place {
            player: number(words)?,
            player_priority: number(words)?,
            volume: number(words)?,
            voices: number(words)?,
            voice_priority: number(words)?,
            ..Place::default()
        };
        let sequence = self.piece.sequence(words, place)?;
        self.piece.bench.request(&mut self.control, sequence);
        Ok(())
    }

    fn stream(&mut self, words: &mut Words<'_>) -> Result<(), String> {
        let player = number(words)?;
        let place = StreamPlace {
            player,
            priority: number(words)?,
            volume: number(words)?,
        };
        let encoding = number(words)?;
        let loops = number::<u8>(words)? != 0;
        let channels = number::<usize>(words)?;
        let (clock, loop_start) = (number(words)?, number(words)?);
        let mut blocks = Vec::new();
        for word in words.by_ref() {
            let samples: usize = word.parse().map_err(|e| format!("{word}: {e}"))?;
            let bytes = match encoding {
                PCM16 => samples * 2,
                ADPCM => 4 + samples.div_ceil(2),
                _ => samples,
            };
            blocks.push((samples, vec![vec![0; bytes]; channels]));
        }
        let strm = Strm {
            encoding,
            loops,
            clock,
            loop_start,
            blocks,
        };
        let archive = stream_archive(strm.file(), place, &STREAM_VOICES);
        let stream = extract_first_stream(&archive).map_err(|e| e.to_string())?;
        self.piece.bench.request_stream(stream);
        Ok(())
    }

    fn run_frames(&mut self, mut frames: u32) {
        while frames > 0 {
            if self.until_frame <= self.until_tick {
                self.until_tick -= self.until_frame;
                self.until_frame = FRAME_CYCLES;
                self.piece.bench.frame(&mut self.control);
                frames -= 1;
            } else {
                self.until_frame -= self.until_tick;
                self.until_tick = TICK_CYCLES;
                self.piece.bench.advance(1);
            }
        }
    }
}
