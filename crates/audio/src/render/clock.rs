use crate::driver::Channel;
use crate::driver::clock::{
    BUS_CLOCK_HZ, CHANNEL_CLOCK_CYCLES, FRAME_CYCLES, SAMPLE_CYCLES, TICK_CYCLES,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub units_per_cycle: u64,
    pub output_frame: u64,
    pub console_sample: u64,
    pub tick: u64,
    pub game_frame: u64,
}

impl Clock {
    pub const fn new(sample_rate: u32) -> Self {
        let units_per_cycle = sample_rate as u64;
        Self {
            units_per_cycle,
            output_frame: BUS_CLOCK_HZ as u64,
            console_sample: SAMPLE_CYCLES as u64 * units_per_cycle,
            tick: TICK_CYCLES as u64 * units_per_cycle,
            game_frame: FRAME_CYCLES as u64 * units_per_cycle,
        }
    }

    pub fn period(&self, channel: &Channel) -> u64 {
        u64::from(channel.period() * CHANNEL_CLOCK_CYCLES) * self.units_per_cycle
    }
}
