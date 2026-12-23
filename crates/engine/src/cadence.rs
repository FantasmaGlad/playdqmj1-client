use core::time::Duration;

use crate::clock::{DS_CPU_HZ, DS_FRAME_CYCLES};
use crate::settings::ValueId;

pub const MIN_RATE: u16 = 30;
pub const MAX_RATE: u16 = 9_999;
const SAME_RATE: f32 = 0.01;
const REFRESHES_PER_PICTURE: u128 = 2;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
const DS_PICTURE: Duration = Duration::from_nanos(
    (REFRESHES_PER_PICTURE * DS_FRAME_CYCLES * NANOS_PER_SECOND / DS_CPU_HZ) as u64,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRate(u16);

impl FrameRate {
    pub const fn new(rate: u16) -> Option<Self> {
        if rate < MIN_RATE || rate > MAX_RATE {
            return None;
        }
        Some(Self(rate))
    }

    pub fn nearest(rate: f32) -> Option<Self> {
        Self::new((rate.floor() as u16).clamp(MIN_RATE, MAX_RATE))
    }

    pub fn at_least(rate: f32) -> Option<Self> {
        let rate = (rate - SAME_RATE).ceil() as u16;
        Self::new(rate.clamp(MIN_RATE, MAX_RATE))
    }

    pub const fn per_second(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameLimit {
    DsNative,
    Rate(FrameRate),
    Stable,
    #[default]
    Unlimited,
}

const fn rate(rate: u16) -> FrameLimit {
    assert!(FrameRate::new(rate).is_some());
    FrameLimit::Rate(FrameRate(rate))
}

impl FrameLimit {
    pub const LISTED: [Self; 16] = [
        Self::DsNative,
        rate(60),
        rate(75),
        rate(90),
        rate(120),
        rate(144),
        rate(165),
        rate(180),
        rate(240),
        rate(360),
        rate(480),
        rate(500),
        rate(1_000),
        rate(2_000),
        Self::Stable,
        Self::Unlimited,
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "ds" => Some(Self::DsNative),
            "stable" => Some(Self::Stable),
            "unlimited" => Some(Self::Unlimited),
            _ => {
                let rate = FrameRate::new(id.parse().ok()?)?;
                (rate.0.to_string() == id).then_some(Self::Rate(rate))
            }
        }
    }

    pub const fn id(self) -> ValueId {
        match self {
            Self::DsNative => ValueId::Name("ds"),
            Self::Rate(rate) => ValueId::Rate(rate),
            Self::Stable => ValueId::Name("stable"),
            Self::Unlimited => ValueId::Name("unlimited"),
        }
    }

    pub const fn label(self) -> ValueId {
        match self {
            Self::DsNative => ValueId::Name("DS 29.91"),
            Self::Rate(rate) => ValueId::Rate(rate),
            Self::Stable => ValueId::Name("Stable"),
            Self::Unlimited => ValueId::Name("Unlimited"),
        }
    }

    pub(crate) fn listed_around(self) -> (usize, usize) {
        let order = |limit: Self| match limit {
            Self::DsNative => 0,
            Self::Rate(rate) => rate.0,
            Self::Stable | Self::Unlimited => u16::MAX,
        };
        let below = |listed: &Self| order(*listed) < order(self);
        let after = Self::LISTED.iter().take_while(|listed| below(listed));
        let after = after.count();
        (after, after)
    }

    pub fn stepped(self, change: i16) -> Option<Self> {
        let from = match self {
            Self::DsNative => MIN_RATE,
            Self::Rate(rate) => rate.0,
            Self::Stable | Self::Unlimited => MAX_RATE,
        };
        FrameRate::new(from.checked_add_signed(change)?).map(Self::Rate)
    }

    pub fn period(self) -> Option<Duration> {
        match self {
            Self::DsNative => Some(DS_PICTURE),
            Self::Rate(rate) => Some(Duration::from_secs(1) / u32::from(rate.0)),
            Self::Stable | Self::Unlimited => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cadence {
    period: Option<Duration>,
    due: Option<Duration>,
    lead: Duration,
}

impl Cadence {
    pub fn wait(&mut self, limit: FrameLimit, now: Duration, lead: Duration) -> Option<Duration> {
        let period = limit.period();
        if period != self.period {
            self.period = period;
            self.due = None;
        }
        self.lead = lead;
        let start = self.due?.saturating_sub(lead);
        (now < start).then_some(start)
    }

    pub fn drawn(&mut self, now: Duration) {
        let Some(period) = self.period else {
            return;
        };
        let latest = now + period + self.lead;
        let next = self.due.map(|due| (due + period).min(latest));
        self.due = Some(next.filter(|next| *next > now).unwrap_or(now + period));
    }
}
