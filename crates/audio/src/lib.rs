#![no_std]

extern crate alloc;

pub mod channel;
pub mod envelope;
pub mod mixer;
pub mod player;
pub mod psg;
pub mod report;
pub mod sequencer;
pub mod volume;

pub use channel::{AudioQuality, DecodedWave};
pub use envelope::{AdsrEnvelope, EnvStage};
pub use mixer::{AudioMetrics, DS_CHANNELS, DsSynth};
pub use player::{AudioCommand, AudioPlayer, TAG_LOAD_SDAT};
pub use report::{AudioRates, OUTPUT_BITS, OUTPUT_CHANNELS, PlayerReport, REPORT_WORDS};
pub use sequencer::{SeqEvent, SseqPlayer, TrackControl};
pub use volume::{MasterVolume, VolumeRamp};
