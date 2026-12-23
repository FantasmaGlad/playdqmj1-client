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
    pub fn new(sample_rate: u32) -> Result<Self, String> {
        let player = AudioPlayer::new(sample_rate);
        if player.sample_rate() != sample_rate {
            return Err(format!("no sound at {sample_rate} Hz"));
        }
        Ok(Self {
            player,
            buffer: vec![0.0; MAX_FRAMES * 2],
            malformed: 0,
        })
    }

    pub fn apply(&mut self, tag: u8, payload: Vec<u8>) -> bool {
        let Some(command) = AudioCommand::from_parts(tag, payload) else {
            self.malformed = self.malformed.saturating_add(1);
            return false;
        };
        drop(self.player.apply(command));
        while self.player.take_retired().is_some() {}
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
        report.applied_commands = report.applied_commands.wrapping_add(self.malformed);
        report.rejected_commands = report.rejected_commands.saturating_add(self.malformed);
        report.output = OutputReport::worklet();
        report.to_words().to_vec()
    }
}
