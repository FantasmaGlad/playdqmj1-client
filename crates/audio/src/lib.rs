#![no_std]

extern crate alloc;

pub mod command;
mod descent;
pub mod driver;
pub mod extract;
pub mod memory;
pub mod output;
pub mod player;
pub mod prepared;
pub mod quality;
pub mod render;
pub mod report;
mod series;
pub mod sounds;
pub mod synth;
pub mod timeline;
pub mod volume;

pub use command::AudioCommand;
pub use extract::{ExtractError, SequenceExtraction, extract_sequence, extract_stream};
pub use memory::CommandMemory;
pub use output::{
    LoadMeter, MeasureGap, OutputFault, OutputNotice, OutputReport, OutputState, Recovery,
    SynthesisLoad, spread_stereo,
};
pub use player::AudioPlayer;
pub use prepared::{PreparedSequence, PreparedStream};
pub use quality::AudioQuality;
pub use report::{
    AudioMetrics, AudioRates, OUTPUT_BITS, OUTPUT_CHANNELS, PlayerReport, REPORT_WORDS,
};
pub use synth::{Retired, Synth};
pub use volume::{MasterVolume, VolumeRamp};
