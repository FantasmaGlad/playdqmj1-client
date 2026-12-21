mod archive;
mod mixing;
mod report;

use playdqmj1_audio::{AudioCommand, AudioPlayer};

use archive::{Patch, Wave};

const SAMPLE_RATE: u32 = 48_000;
const BASE_KEY: u8 = 60;
const PCM8: u8 = 0;
const PCM16: u8 = 1;
const ADPCM: u8 = 2;
const WAVE_KIND: u8 = 1;
const PSG_KIND: u8 = 2;
const NOISE_KIND: u8 = 3;

fn start(bytecode: &[u8], patches: &[Patch], waves: &[Wave]) -> AudioPlayer {
    let mut player = AudioPlayer::new(SAMPLE_RATE);
    player.apply(AudioCommand::LoadSdat(archive::sdat(
        bytecode, patches, waves,
    )));
    player.apply(AudioCommand::Play(0));
    assert_eq!(player.report().rejected_commands, 0);
    player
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
