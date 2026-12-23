pub const REFRESHES_PER_STEP: u32 = 2;

const SHORTEST_PAUSE: u16 = 16;
const PAUSE_STRIDE: u16 = 8;
const AWAITS_KEY: u8 = 7;

pub(crate) const LONGEST_PAUSE: u16 = SHORTEST_PAUSE + PAUSE_STRIDE * (AWAITS_KEY as u16 - 1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pace {
    #[default]
    Original,
    Double,
    Quadruple,
}

impl Pace {
    pub const fn steps(self) -> u32 {
        match self {
            Self::Original => 1,
            Self::Double => 2,
            Self::Quadruple => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageSpeed(u8);

impl Default for MessageSpeed {
    fn default() -> Self {
        Self(1)
    }
}

impl MessageSpeed {
    pub fn new(setting: u8) -> Option<Self> {
        (setting <= AWAITS_KEY).then_some(Self(setting))
    }

    pub fn pause_steps(self) -> Option<u16> {
        (self.0 != AWAITS_KEY).then(|| SHORTEST_PAUSE + PAUSE_STRIDE * u16::from(self.0))
    }
}
