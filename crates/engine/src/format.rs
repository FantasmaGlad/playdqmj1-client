use core::cmp::Ordering;
use core::fmt;

use crate::layout::{DS_SCREEN_HEIGHT, DS_SCREEN_WIDTH};
use crate::settings::ValueId;

pub const MAX_RATIO_TERM: u8 = 99;
const WIDEST: u32 = 4;
const TALLEST: u32 = 3;
const LONGEST_SIDE: u32 = DS_SCREEN_HEIGHT * WIDEST;
const _: () = assert!(LONGEST_SIDE == DS_SCREEN_WIDTH * TALLEST);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    width: u8,
    height: u8,
}

impl Ratio {
    pub const DS: Self = Self {
        width: 4,
        height: 3,
    };

    pub const fn new(width: u8, height: u8) -> Option<Self> {
        let (wide, tall) = (width as u32, height as u32);
        if width == 0
            || height == 0
            || width > MAX_RATIO_TERM
            || height > MAX_RATIO_TERM
            || wide > tall * WIDEST
            || tall > wide * TALLEST
        {
            return None;
        }
        Some(Self { width, height })
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (width, height) = text.split_once(':')?;
        let ratio = Self::new(width.parse().ok()?, height.parse().ok()?)?;
        (ratio.to_string() == text).then_some(ratio)
    }

    pub const fn stepped(self, width: i8, height: i8) -> Option<Self> {
        match (
            self.width.checked_add_signed(width),
            self.height.checked_add_signed(height),
        ) {
            (Some(width), Some(height)) => Self::new(width, height),
            _ => None,
        }
    }

    fn compared(self, other: Self) -> Ordering {
        let ((wide, tall), (other_wide, other_tall)) = (self.terms(), other.terms());
        (wide * other_tall).cmp(&(other_wide * tall))
    }

    const fn terms(self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    fn fit(self, (width, height): (u32, u32)) -> (u32, u32) {
        let (wide, tall) = self.terms();
        if width * tall >= height * wide {
            ((height * wide / tall).max(1), height)
        } else {
            (width, (width * tall / wide).max(1))
        }
    }
}

impl fmt::Display for Ratio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.width, self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PictureFormat {
    #[default]
    Auto,
    Window,
    Fixed(Ratio),
}

const fn fixed(width: u8, height: u8) -> PictureFormat {
    assert!(Ratio::new(width, height).is_some());
    PictureFormat::Fixed(Ratio { width, height })
}

impl PictureFormat {
    pub const LISTED: [Self; 11] = [
        Self::Auto,
        Self::Window,
        fixed(4, 3),
        fixed(3, 2),
        fixed(16, 10),
        fixed(16, 9),
        fixed(21, 9),
        fixed(32, 9),
        fixed(1, 1),
        fixed(3, 4),
        fixed(9, 16),
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "auto" => Some(Self::Auto),
            "window" => Some(Self::Window),
            _ => Ratio::parse(id).map(Self::Fixed),
        }
    }

    pub(crate) fn listed_around(self) -> Option<(usize, usize)> {
        let Self::Fixed(ratio) = self else {
            return None;
        };
        let mut listed = Self::LISTED.iter().enumerate();
        let mut last = 0;
        let outward = ratio.compared(Ratio::DS);
        let found = listed.find_map(|(index, listed)| {
            let Self::Fixed(listed) = listed else {
                return None;
            };
            let side = listed.compared(Ratio::DS);
            if listed.compared(ratio) == Ordering::Equal {
                return Some((index, index + 1));
            }
            if listed.compared(ratio) == outward && side == outward {
                return Some((last + 1, index));
            }
            if side == outward || side == Ordering::Equal {
                last = index;
            }
            None
        });
        Some(found.unwrap_or((last + 1, last + 1)))
    }

    pub const fn id(self) -> ValueId {
        match self {
            Self::Auto => ValueId::Name("auto"),
            Self::Window => ValueId::Name("window"),
            Self::Fixed(ratio) => ValueId::Ratio(ratio),
        }
    }

    pub const fn label(self) -> ValueId {
        match self {
            Self::Auto => ValueId::Name("Auto"),
            Self::Window => ValueId::Name("Window"),
            Self::Fixed(ratio) => ValueId::Ratio(ratio),
        }
    }

    pub fn fit(self, area: (u32, u32)) -> (u32, u32) {
        match self {
            Self::Auto | Self::Window => bounded(area),
            Self::Fixed(ratio) => ratio.fit(area),
        }
    }

    pub fn ds_canvas(self, area: (u32, u32)) -> (u32, u32) {
        match self {
            Self::Auto => (DS_SCREEN_WIDTH, DS_SCREEN_HEIGHT),
            Self::Window => widened(area),
            Self::Fixed(ratio) => widened(ratio.terms()),
        }
    }
}

fn bounded((width, height): (u32, u32)) -> (u32, u32) {
    let widest = height.saturating_mul(WIDEST);
    let tallest = width.saturating_mul(TALLEST);
    (width.min(widest), height.min(tallest))
}

fn widened((wide, tall): (u32, u32)) -> (u32, u32) {
    let (wide, tall) = (wide.max(1), tall.max(1));
    let longer = |side: u32, across: u32, along: u32, least: u32| {
        let added = (side * along).saturating_sub(least * across);
        let margin = (added + across) / (across * 2);
        (least + margin * 2).min(LONGEST_SIDE)
    };
    if wide * DS_SCREEN_HEIGHT >= tall * DS_SCREEN_WIDTH {
        let width = longer(DS_SCREEN_HEIGHT, tall, wide, DS_SCREEN_WIDTH);
        (width, DS_SCREEN_HEIGHT)
    } else {
        let height = longer(DS_SCREEN_WIDTH, wide, tall, DS_SCREEN_HEIGHT);
        (DS_SCREEN_WIDTH, height)
    }
}
