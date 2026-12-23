#![no_std]

extern crate alloc;

mod action;
mod actors;
pub mod few;
pub mod fx;
pub mod gap;
pub mod lengths;
pub mod moment;
pub mod opening;
pub mod pace;
mod play;
pub mod script;
pub mod stage;
pub mod tables;
mod window;

pub use few::{Few, Full};
pub use fx::{Fx, Point};
pub use gap::Gap;
pub use lengths::{EFFECT_FILES, LengthError, Lengths, MAX_FRAMES};
pub use moment::{
    Actor, Camera, Caption, EffectPlay, Fill, Line, MAX_EFFECTS, MAX_GAPS, MAX_SOUNDS, Moment,
    Number, NumberKind, OPAQUE, Phase, Posture, Sound, Vitals,
};
pub use opening::{Figure, Master, Opening, OpeningError};
pub use pace::{MessageSpeed, Pace, REFRESHES_PER_STEP};
pub use play::LONGEST_SCRIPT;
pub use script::{Script, ScriptError};
pub use stage::{Stage, StageError};
pub use tables::StageTables;
pub use window::MAX_WAITS;
