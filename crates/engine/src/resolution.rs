use crate::cadence::FrameRate;
use crate::diagnostics::{Measure, Reading, cause};
use crate::layout::ViewportRect;
use crate::output::OutputLimits;
use crate::settings::ValueId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scale {
    Half,
    TwoThirds,
    ThreeQuarters,
    Whole,
    OneAndHalf,
    Double,
}

impl Scale {
    pub const ALL: [Self; 6] = [
        Self::Half,
        Self::TwoThirds,
        Self::ThreeQuarters,
        Self::Whole,
        Self::OneAndHalf,
        Self::Double,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Half => "50",
            Self::TwoThirds => "67",
            Self::ThreeQuarters => "75",
            Self::Whole => "100",
            Self::OneAndHalf => "150",
            Self::Double => "200",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Half => "50%",
            Self::TwoThirds => "67%",
            Self::ThreeQuarters => "75%",
            Self::Whole => "100%",
            Self::OneAndHalf => "150%",
            Self::Double => "200%",
        }
    }

    const fn terms(self) -> (u32, u32) {
        match self {
            Self::Half => (1, 2),
            Self::TwoThirds => (2, 3),
            Self::ThreeQuarters => (3, 4),
            Self::Whole => (1, 1),
            Self::OneAndHalf => (3, 2),
            Self::Double => (2, 1),
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn lower(self) -> Option<Self> {
        Self::ALL.get(self.index().checked_sub(1)?).copied()
    }

    pub fn higher(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub fn pixels(self) -> f32 {
        let (times, over) = self.terms();
        let side = times as f32 / over as f32;
        side * side
    }

    const fn edge(self, at: u32) -> u32 {
        let (times, over) = self.terms();
        at.saturating_mul(times * 2).saturating_add(over) / (over * 2)
    }

    pub fn size(self, (width, height): (u32, u32)) -> (u32, u32) {
        (self.edge(width).max(1), self.edge(height).max(1))
    }

    pub const fn rect(self, rect: ViewportRect) -> ViewportRect {
        let (left, width) = self.span(rect.x, rect.width);
        let (top, height) = self.span(rect.y, rect.height);
        ViewportRect {
            x: left,
            y: top,
            width,
            height,
        }
    }

    const fn span(self, at: u32, length: u32) -> (u32, u32) {
        let end = self.edge(at + length);
        let start = self.edge(at);
        if start < end {
            (start, end - start)
        } else {
            (end.saturating_sub(1), 1)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    #[default]
    Auto,
    Fixed(Scale),
}

impl Resolution {
    pub const LISTED: [Self; Scale::ALL.len() + 1] = [
        Self::Auto,
        Self::Fixed(Scale::Half),
        Self::Fixed(Scale::TwoThirds),
        Self::Fixed(Scale::ThreeQuarters),
        Self::Fixed(Scale::Whole),
        Self::Fixed(Scale::OneAndHalf),
        Self::Fixed(Scale::Double),
    ];

    pub const fn id(self) -> ValueId {
        ValueId::Name(match self {
            Self::Auto => "auto",
            Self::Fixed(scale) => scale.id(),
        })
    }

    pub const fn label(self) -> ValueId {
        ValueId::Name(match self {
            Self::Auto => "Auto",
            Self::Fixed(scale) => scale.label(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Refusals([Option<&'static str>; Scale::ALL.len()]);

impl Refusals {
    pub const fn refuse(&mut self, scale: Scale, cause: &'static str) {
        self.0[scale.index()] = Some(cause);
    }

    pub const fn allow(&mut self, scale: Scale) {
        self.0[scale.index()] = None;
    }

    pub const fn refuses(&self, resolution: Resolution) -> bool {
        match resolution {
            Resolution::Auto => false,
            Resolution::Fixed(scale) => self.0[scale.index()].is_some(),
        }
    }

    pub fn gap(
        &self,
        scale: Scale,
        limits: OutputLimits,
        sizes: [Option<(u32, u32)>; 2],
    ) -> Option<&'static str> {
        let refused = self.0[scale.index()];
        let mut sizes = sizes.into_iter().flatten();
        let fits = sizes.all(|size| {
            let (width, height) = scale.size(size);
            width.max(height) <= limits.max_texture_size
        });
        refused.or((!fits).then_some(cause::TOO_LARGE))
    }

    pub fn granted(
        &self,
        wanted: Scale,
        limits: OutputLimits,
        sizes: [Option<(u32, u32)>; 2],
    ) -> Scale {
        let mut scale = wanted;
        while self.gap(scale, limits, sizes).is_some()
            && let Some(lower) = scale.lower()
        {
            scale = lower;
        }
        scale
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolutionReport {
    pub scale: Measure<Scale>,
    pub target_ms: Reading,
    pub stable: Measure<FrameRate>,
    pub is_gpu_timed: bool,
    pub gaps: [Option<&'static str>; Scale::ALL.len()],
    pub gpu_ms: [Option<f32>; Scale::ALL.len()],
    pub console_gpu_ms: Option<f32>,
}

impl Default for ResolutionReport {
    fn default() -> Self {
        Self {
            scale: Err(cause::NO_FRAME),
            target_ms: Err(cause::NO_FRAME),
            stable: Err(cause::NO_FRAME),
            is_gpu_timed: false,
            gaps: [None; Scale::ALL.len()],
            gpu_ms: [None; Scale::ALL.len()],
            console_gpu_ms: None,
        }
    }
}

impl ResolutionReport {
    pub const fn gap(&self, resolution: Resolution) -> Option<&'static str> {
        match resolution {
            Resolution::Auto => None,
            Resolution::Fixed(scale) => self.gaps[scale.index()],
        }
    }
}
