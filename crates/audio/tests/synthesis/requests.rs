use std::sync::Arc;

use playdqmj1_audio::driver::Control;
use playdqmj1_audio::driver::clock::{FRAME_CYCLES, TICK_CYCLES};
use playdqmj1_audio::{AudioCommand, AudioPlayer, AudioQuality, PreparedSequence};

use crate::archive::{Place, pack, sbnk, sseq, swar};
use crate::mixing::pcm16;
use crate::trace::{Piece, Trace, Words, number};
use crate::{BASE_KEY, QUALITIES, SAMPLE_RATE, WAVE_KIND, extract, held_note, patch, render};

const REQUESTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/synthesis/requests");
const BANK: &str = include_str!("bank.txt");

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
        };
        let sequence = self.piece.sequence(words, place)?;
        self.piece.bench.request(&mut self.control, sequence);
        Ok(())
    }

    fn run_frames(&mut self, mut frames: u32) {
        while frames > 0 {
            if self.until_frame <= self.until_tick {
                self.until_tick -= self.until_frame;
                self.until_frame = FRAME_CYCLES;
                self.control.frame(self.piece.bench.driver());
                frames -= 1;
            } else {
                self.until_frame -= self.until_tick;
                self.until_tick = TICK_CYCLES;
                self.piece.bench.advance(1);
            }
        }
    }
}

#[test]
fn requests_of_the_game_write_the_registers_of_the_console() -> Result<(), String> {
    let mut played = 0;
    for entry in std::fs::read_dir(REQUESTS).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let steps = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let (trace, expected) = Game::run(&steps)?;
        assert_eq!(trace, expected, "{name}");
        played += 1;
    }
    assert_eq!(played, 6);
    Ok(())
}

fn note_on(place: Place, sequence: &[u8]) -> Result<Arc<PreparedSequence>, String> {
    let voice = patch(WAVE_KIND);
    let waves = [pcm16(24_000.0, 0, &[16_384; 64])];
    let files = [
        sseq(sequence),
        sbnk(&[(voice.kind, voice.record())]),
        swar(&waves),
    ];
    let sequence = extract(&pack(&files, place), 0).map_err(|e| e.to_string())?;
    Ok(Arc::new(sequence))
}

fn on(player: u8, player_priority: u8) -> Place {
    Place {
        player_priority,
        player,
        ..Place::default()
    }
}

#[test]
fn every_sequence_is_handed_back_once_and_none_is_refused_for_want_of_room() -> Result<(), String> {
    for quality in QUALITIES {
        let mut output = AudioPlayer::new(SAMPLE_RATE);
        output.apply(AudioCommand::SetQuality(quality));
        let mut handed_back = 0;
        let mut requested = Vec::new();
        for request in 0..200u8 {
            let player = request.wrapping_mul(7) % 32;
            let sequence = note_on(on(player, 0), &held_note(40 + player))?;
            requested.push(Arc::clone(&sequence));
            handed_back += usize::from(output.apply(AudioCommand::Play(sequence)).is_some());
            render(&mut output, 300);
        }
        assert_eq!(output.report().rejected_commands, 0);
        let playing = output.report().metrics.map(|m| m.sequence_players);
        assert_eq!(playing.map(u32::count_ones), Some(16));
        handed_back += usize::from(output.apply(AudioCommand::StopAll).is_some());
        render(&mut output, 4_096);
        while output.take_retired().is_some() {
            handed_back += 1;
        }
        assert_eq!(handed_back, requested.len());
        assert!(
            requested
                .iter()
                .all(|sequence| Arc::strong_count(sequence) == 1)
        );
        assert!(render(&mut output, 256).iter().all(|v| *v == 0.0));
    }
    Ok(())
}

#[test]
fn a_weaker_sequence_is_refused_handed_back_and_counted() -> Result<(), String> {
    let mut output = AudioPlayer::new(SAMPLE_RATE);
    let strong = note_on(on(3, 64), &held_note(BASE_KEY))?;
    let weak = note_on(on(3, 63), &held_note(BASE_KEY))?;
    assert_eq!(output.apply(AudioCommand::Play(strong)), None);
    let refused = output.apply(AudioCommand::Play(Arc::clone(&weak)));
    assert_eq!(refused, Some(weak));
    assert_eq!(output.report().rejected_commands, 1);
    Ok(())
}

#[test]
fn a_music_and_an_effect_sound_together_and_stop_apart() -> Result<(), String> {
    let mut output = AudioPlayer::new(SAMPLE_RATE);
    output.apply(AudioCommand::SetQuality(AudioQuality::High));
    let level = |output: &mut AudioPlayer| -> f32 { render(output, 1_600)[3_198] };
    output.apply(AudioCommand::Play(note_on(
        on(0, 64),
        &held_note(BASE_KEY),
    )?));
    let alone = {
        level(&mut output);
        level(&mut output)
    };
    output.apply(AudioCommand::Play(note_on(on(3, 0), &held_note(BASE_KEY))?));
    let together = {
        level(&mut output);
        level(&mut output)
    };
    assert!((together - alone * 2.0).abs() < 1e-4, "{alone} {together}");
    let quieter = AudioCommand::Fade {
        player: 0,
        volume: 0,
        frames: 1,
    };
    output.apply(quieter);
    let faded = {
        level(&mut output);
        level(&mut output)
    };
    assert!((faded - alone).abs() < 1e-4, "{alone} {faded}");
    output.apply(AudioCommand::Stop {
        player: 3,
        frames: 0,
    });
    level(&mut output);
    assert_eq!(level(&mut output).to_bits(), 0);
    let playing = output.report().metrics.map(|m| m.sequence_players);
    assert_eq!(playing, Some(1));
    Ok(())
}
