use core::fmt;

use playdqmj1_audio::{MeasureGap, OutputFault};

pub type Measure<T> = Result<T, &'static str>;
pub type Reading = Measure<f32>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuReading {
    pub ms: Reading,
    pub sample: u64,
}

pub mod cause {
    use super::{MeasureGap, OutputFault};

    pub const NO_FRAME: &str = "no_frame";
    pub const AFTER_PAUSE: &str = "after_pause";
    pub const NOT_ENOUGH_FRAMES: &str = "not_enough_frames";
    pub const BELOW_CLOCK_RESOLUTION: &str = "below_clock_resolution";
    pub const NOT_FINITE: &str = "not_finite";
    pub const NOT_PRESENTED: &str = "not_presented";
    pub const NO_SURFACE: &str = "no_surface";
    pub const PENDING: &str = "pending";
    pub const UNSUPPORTED: &str = "unsupported";
    pub const NOT_EXPOSED: &str = "not_exposed";
    pub const NO_ROM: &str = "no_rom";
    pub const NO_MODEL: &str = "no_model";
    pub const NO_SEQUENCE: &str = "no_sequence";
    pub const NO_AUDIO_REPORT: &str = "no_audio_report";
    pub const NOT_REPORTED: &str = "not_reported";
    pub const NATIVE_TARGET: &str = "native_target";
    pub const F3_CLOSED: &str = "f3_closed";

    const OWN: [&str; 16] = [
        NO_FRAME,
        AFTER_PAUSE,
        NOT_ENOUGH_FRAMES,
        BELOW_CLOCK_RESOLUTION,
        NOT_FINITE,
        NOT_PRESENTED,
        NO_SURFACE,
        PENDING,
        UNSUPPORTED,
        NOT_EXPOSED,
        NO_ROM,
        NO_MODEL,
        NO_SEQUENCE,
        NO_AUDIO_REPORT,
        NOT_REPORTED,
        NATIVE_TARGET,
    ];

    pub fn snapshot() -> impl Iterator<Item = &'static str> {
        OWN.into_iter()
            .chain(MeasureGap::ALL.map(MeasureGap::id))
            .chain(OutputFault::ALL.map(OutputFault::id))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Shown<'a, T>(pub &'a Measure<T>);

impl<T: fmt::Display> fmt::Display for Shown<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Ok(value) => value.fmt(f),
            Err(cause) => write!(f, "n/a ({})", Words(cause)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Words<'a>(pub &'a str);

impl fmt::Display for Words<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, word) in self.0.split('_').enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            f.write_str(word)?;
        }
        Ok(())
    }
}
