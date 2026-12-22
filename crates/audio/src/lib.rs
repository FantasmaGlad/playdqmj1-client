#![no_std]

extern crate alloc;

pub mod channel;
pub mod driver;
pub mod envelope;
pub mod extract;
pub mod memory;
pub mod mixer;
pub mod output;
pub mod player;
pub mod prepared;
pub mod psg;
pub mod report;
pub mod sequencer;
mod series;
pub mod sounds;
pub mod volume;

pub use channel::AudioQuality;
pub use envelope::{AdsrEnvelope, EnvStage};
pub use extract::{ExtractError, extract_sequence};
pub use memory::CommandMemory;
pub use mixer::{AudioMetrics, DS_CHANNELS, DsSynth};
pub use output::{
    LoadMeter, MeasureGap, OutputFault, OutputNotice, OutputReport, OutputState, Recovery,
    SynthesisLoad, spread_stereo,
};
pub use player::{AudioCommand, AudioPlayer};
pub use prepared::PreparedSequence;
pub use report::{AudioRates, OUTPUT_BITS, OUTPUT_CHANNELS, PlayerReport, REPORT_WORDS};
pub use sequencer::{MAX_TICK_EVENTS, SeqEvent, SseqPlayer, TrackControl};
pub use volume::{MasterVolume, VolumeRamp};
