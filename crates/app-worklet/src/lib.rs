use playdqmj1_audio::{AudioCommand, AudioPlayer, OutputReport};
use wasm_bindgen::prelude::*;

pub const MAX_FRAMES: usize = 1_024;

#[wasm_bindgen]
#[derive(Debug)]
pub struct WorkletPlayer {
    player: AudioPlayer,
    buffer: Vec<f32>,
    malformed: u32,
}

#[wasm_bindgen]
impl WorkletPlayer {
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: u32) -> Self {
        Self {
            player: AudioPlayer::new(sample_rate),
            buffer: vec![0.0; MAX_FRAMES * 2],
            malformed: 0,
        }
    }

    pub fn apply(&mut self, tag: u8, payload: Vec<u8>) -> bool {
        let Some(command) = AudioCommand::from_parts(tag, payload) else {
            self.malformed = self.malformed.saturating_add(1);
            return false;
        };
        let mut retired = self.player.apply(command);
        while retired.is_some() {
            retired = self.player.take_retired();
        }
        true
    }

    pub fn render(&mut self, frames: usize) -> usize {
        let frames = frames.min(MAX_FRAMES);
        self.player.render(&mut self.buffer[..frames * 2]);
        frames
    }

    pub fn output_ptr(&self) -> *const f32 {
        self.buffer.as_ptr()
    }

    pub fn report(&self) -> Vec<u32> {
        let mut report = self.player.report();
        report.rejected_commands = report.rejected_commands.saturating_add(self.malformed);
        report.output = OutputReport::worklet();
        report.to_words().to_vec()
    }
}
