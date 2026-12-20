#![no_std]

extern crate alloc;

pub mod adpcm;
pub mod channel;
pub mod envelope;
pub mod mixer;
pub mod psg;
pub mod sequencer;

pub use adpcm::{DecodedWave, decode_ima_adpcm, decode_swav};
pub use channel::AudioQuality;
pub use envelope::{AdsrEnvelope, EnvStage};
pub use mixer::{AudioMetrics, DS_CHANNELS, DsSynth};
pub use sequencer::{SeqEvent, SseqPlayer, TrackControl};
