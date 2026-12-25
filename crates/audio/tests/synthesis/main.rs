mod archive;
mod driver;
mod extract;
mod game;
mod lifetime;
mod mixing;
mod report;
mod requests;
mod silence;
mod spectrum;
mod streams;
mod trace;

use std::borrow::Cow;
use std::sync::Arc;

use playdqmj1_audio::{
    AudioCommand, AudioPlayer, AudioQuality, ExtractError, PreparedSequence, PreparedStream,
    extract_sequence, extract_stream,
};
use playdqmj1_core::formats::audio::Sdat;

use archive::{Patch, Wave};

const SAMPLE_RATE: u32 = 48_000;
const BASE_KEY: u8 = 60;
const PCM8: u8 = 0;
const PCM16: u8 = 1;
const ADPCM: u8 = 2;
const WAVE_KIND: u8 = 1;
const PSG_KIND: u8 = 2;
const NOISE_KIND: u8 = 3;
const CHANNEL_CLOCK_HZ: f64 = 16_756_991.0;
const QUALITIES: [AudioQuality; 3] = [
    AudioQuality::Classic,
    AudioQuality::High,
    AudioQuality::Ultra,
];

fn timer_of(hertz: f64) -> u16 {
    (CHANNEL_CLOCK_HZ / hertz).round() as u16
}

fn start(bytecode: &[u8], patches: &[Patch], waves: &[Wave]) -> AudioPlayer {
    player_of(AudioQuality::Ultra, bytecode, patches, waves)
}

fn player_of(
    quality: AudioQuality,
    bytecode: &[u8],
    patches: &[Patch],
    waves: &[Wave],
) -> AudioPlayer {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::SetQuality(quality));
    match extract(&archive::sdat(bytecode, patches, waves), 0) {
        Ok(sequence) => assert_eq!(player.apply(AudioCommand::Play(Arc::new(sequence))), None),
        Err(err) => unreachable!("the generated archive must be valid: {err}"),
    }
    player
}

fn extract(archive: &[u8], sequence: usize) -> Result<PreparedSequence, ExtractError> {
    let sdat = Sdat::parse(archive).map_err(ExtractError::Format)?;
    extract_sequence(sdat.index(), sequence, |range| {
        archive.get(range).map(Cow::Borrowed)
    })
}

fn extract_first_stream(archive: &[u8]) -> Result<PreparedStream, ExtractError> {
    let sdat = Sdat::parse(archive).map_err(ExtractError::Format)?;
    extract_stream(sdat.index(), 0, |range| {
        archive.get(range).map(Cow::Borrowed)
    })
}

fn render(player: &mut AudioPlayer, frames: usize) -> Vec<f32> {
    let mut pcm = vec![0.0f32; frames * 2];
    player.render(&mut pcm);
    pcm
}

const fn patch(kind: u8) -> Patch {
    Patch {
        kind,
        wave: 0,
        base_key: BASE_KEY,
        pan: 64,
    }
}

const fn held_note(note: u8) -> [u8; 8] {
    [note, 127, 0xFF, 0x7F, 0x80, 0xFF, 0x7F, 0xFF]
}
