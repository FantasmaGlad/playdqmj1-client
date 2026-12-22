use playdqmj1_gfx::TimingState;

use super::Display;
use crate::auto_resolution::{AutoResolution, FrameLoad, target_ms};
use crate::cadence::FrameLimit;
use crate::diagnostics::{Reading, Words, cause, in_mean};
use crate::format::PictureFormat;
use crate::output::{OutputLimits, Sizing, effective_quality};
use crate::resolution::{Refusals, Resolution, ResolutionReport, Scale};
use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};

const SETTLE_READINGS: u32 = 8;
const SMOOTHING_READINGS: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub period_ms: f32,
    pub cpu_ms: Reading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Conditions {
    sizes: [Option<(u32, u32)>; 2],
    display: DisplayMode,
    format: PictureFormat,
    quality: QualityPreset,
    vsync: VsyncMode,
    limit: FrameLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Mean {
    count: u32,
    ms: f32,
}

#[derive(Debug, Default)]
struct ScaleCosts {
    triangles: [Option<u32>; 2],
    scale: Option<Scale>,
    settled: u32,
    means: [Mean; Scale::ALL.len()],
}

impl ScaleCosts {
    fn record(&mut self, scale: Scale, triangles: [Option<u32>; 2], ms: f32) {
        if self.triangles != triangles {
            *self = Self {
                triangles,
                ..Self::default()
            };
        }
        if self.scale != Some(scale) {
            self.scale = Some(scale);
            self.settled = 0;
        }
        if self.settled < SETTLE_READINGS {
            self.settled += 1;
            return;
        }
        let mean = &mut self.means[scale.index()];
        mean.count = (mean.count + 1).min(SMOOTHING_READINGS);
        mean.ms += (ms - mean.ms) / mean.count as f32;
    }

    fn ms(&self) -> [Option<f32>; Scale::ALL.len()] {
        self.means.map(|mean| (mean.count > 0).then_some(mean.ms))
    }
}

#[derive(Debug)]
pub(super) struct ResolutionControl {
    auto: AutoResolution,
    refusals: Refusals,
    conditions: Option<Conditions>,
    costs: ScaleCosts,
    pace: Option<Pace>,
    refresh_hz: Reading,
    readings: u64,
    target_ms: Reading,
    scale: Result<Scale, &'static str>,
    kept: Resolution,
    reverted: Option<Resolution>,
    lowered: Option<(Scale, Scale)>,
}

impl Default for ResolutionControl {
    fn default() -> Self {
        Self {
            auto: AutoResolution::default(),
            refusals: Refusals::default(),
            conditions: None,
            costs: ScaleCosts::default(),
            pace: None,
            refresh_hz: Err(cause::NOT_REPORTED),
            readings: 0,
            target_ms: Err(cause::NO_FRAME),
            scale: Err(cause::NO_FRAME),
            kept: Resolution::default(),
            reverted: None,
            lowered: None,
        }
    }
}

impl ResolutionControl {
    pub(super) fn forget_device(&mut self) {
        *self = Self {
            refresh_hz: self.refresh_hz,
            kept: self.kept,
            ..Self::default()
        };
    }

    fn follow(&mut self, conditions: Conditions) {
        let Some(known) = self.conditions.replace(conditions) else {
            return;
        };
        if known == conditions {
            return;
        }
        self.auto.rearm();
        self.costs = ScaleCosts::default();
        if known.sizes != conditions.sizes || known.quality != conditions.quality {
            self.refusals = Refusals::default();
        }
    }

    fn reading(
        &mut self,
        readings: u64,
        last_ms: Option<f32>,
        triangles: [Option<u32>; 2],
    ) -> Option<f32> {
        let known = core::mem::replace(&mut self.readings, readings);
        let ms = last_ms.filter(|_| known != readings)?;
        if let Ok(scale) = self.scale {
            self.costs.record(scale, triangles, ms);
        }
        Some(ms)
    }

    fn steer(&mut self, gpu_ms: Option<f32>) {
        let pace = self.pace.take();
        match (self.target_ms, pace) {
            (Ok(target_ms), Some(pace)) => {
                let load = FrameLoad {
                    period_ms: pace.period_ms,
                    cpu_ms: in_mean(pace.cpu_ms).ok(),
                    gpu_ms,
                };
                self.auto.observe(target_ms, load);
            }
            (Err(cause::CONSOLE_PICTURE) | Ok(_), _) => {}
            (Err(_), _) => self.auto.reset(),
        }
    }

    fn settle(&mut self, chosen: Resolution, refusal: Option<&'static str>) -> Option<String> {
        let Some(cause) = refusal else {
            self.kept = chosen;
            return None;
        };
        let scale = self.scale.ok()?;
        self.refusals.refuse(scale, cause);
        if chosen == Resolution::Fixed(scale) && self.kept != chosen {
            self.reverted = Some(self.kept);
        }
        let cause = Words(cause);
        Some(format!(
            "resolution {} refused by the gpu: {cause}",
            scale.label()
        ))
    }

    fn wanted(&self, settings: Settings) -> Scale {
        match settings.resolution {
            Resolution::Fixed(scale) => scale,
            Resolution::Auto => self.auto.scale(),
        }
    }
}

impl Display {
    pub const fn pace(&mut self, pace: Pace) {
        self.resolution.pace = Some(pace);
    }

    pub const fn set_refresh_hz(&mut self, refresh_hz: Reading) {
        self.resolution.refresh_hz = refresh_hz;
    }

    pub const fn take_reverted(&mut self) -> Option<Resolution> {
        self.resolution.reverted.take()
    }

    pub fn resolution(&self) -> ResolutionReport {
        let control = &self.resolution;
        let limits = self.limits();
        let gap = |scale| control.refusals.gap(scale, limits?, self.sizes());
        ResolutionReport {
            scale: control.scale,
            target_ms: control.target_ms,
            gaps: Scale::ALL.map(gap),
            gpu_ms: control.costs.ms(),
        }
    }

    pub(super) fn needs_gpu_for_resolution(&self) -> bool {
        self.resolution.target_ms.is_ok() && self.resolution.auto.needs_gpu()
    }

    pub(super) fn scale_for(&self, settings: Settings, limits: OutputLimits) -> Scale {
        let control = &self.resolution;
        let wanted = control.wanted(settings);
        control.refusals.granted(wanted, limits, self.sizes())
    }

    pub(super) fn choose_sizing(&mut self, settings: Settings, limits: OutputLimits) -> Sizing {
        let timer = self.renderer.as_ref().map(|renderer| {
            let timer = renderer.timer();
            (timer.state(), timer.readings(), timer.last_ms())
        });
        let (state, readings, last_ms) = timer.unwrap_or((TimingState::Unsupported, 0, None));
        let quality = effective_quality(settings);
        let conditions = Conditions {
            sizes: self.sizes(),
            display: settings.display,
            format: settings.format,
            quality,
            vsync: settings.vsync,
            limit: settings.limit,
        };
        let follows_screen = self.unlocked_mode().is_err();
        let control = &mut self.resolution;
        control.target_ms = match settings.resolution {
            _ if quality == QualityPreset::Classic => Err(cause::CONSOLE_PICTURE),
            Resolution::Fixed(_) => Err(cause::FIXED_RESOLUTION),
            Resolution::Auto if state == TimingState::Unsupported => Err(cause::UNSUPPORTED),
            Resolution::Auto => target_ms(settings, follows_screen, control.refresh_hz),
        };
        control.follow(conditions);
        let gpu_ms = control.reading(readings, last_ms, self.drawn_triangles);
        control.steer(gpu_ms);
        if quality == QualityPreset::Classic {
            control.scale = Err(cause::CONSOLE_PICTURE);
            return Sizing::Fixed(Scale::Whole);
        }
        let scale = self.scale_for(settings, limits);
        self.resolution.scale = Ok(scale);
        self.tell_lowered(settings, limits, scale);
        match settings.resolution {
            Resolution::Auto => Sizing::Auto(scale),
            Resolution::Fixed(_) => Sizing::Fixed(scale),
        }
    }

    fn tell_lowered(&mut self, settings: Settings, limits: OutputLimits, scale: Scale) {
        let wanted = self.resolution.wanted(settings);
        let lowered = (wanted != scale).then_some((wanted, scale));
        if self.resolution.lowered == lowered {
            return;
        }
        self.resolution.lowered = lowered;
        let sizes = self.sizes();
        if let Some(cause) = self.resolution.refusals.gap(wanted, limits, sizes) {
            self.events.push(format!(
                "resolution {} not drawn, {} instead: {}",
                wanted.label(),
                scale.label(),
                Words(cause)
            ));
        }
    }

    pub(super) fn follow_creations(&mut self, settings: Settings) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let refusal = renderer.take_refusal();
        if refusal.is_some() || !renderer.is_creating() {
            let event = self.resolution.settle(settings.resolution, refusal);
            self.events.extend(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_refused_at_its_creation_returns_to_the_one_before() {
        let (whole, double) = (
            Resolution::Fixed(Scale::Whole),
            Resolution::Fixed(Scale::Double),
        );
        let mut control = ResolutionControl {
            scale: Ok(Scale::Whole),
            ..ResolutionControl::default()
        };
        assert_eq!(control.settle(whole, None), None);
        control.scale = Ok(Scale::Double);
        let refused = control.settle(double, Some(cause::OUT_OF_MEMORY));
        assert_eq!(
            refused.as_deref(),
            Some("resolution 200% refused by the gpu: out of memory")
        );
        assert_eq!(control.reverted.take(), Some(whole));
        let limits = OutputLimits {
            multisampling: true,
            max_texture_size: 8_192,
        };
        let sizes = [Some((640, 480)), None];
        assert_eq!(
            control.refusals.gap(Scale::Double, limits, sizes),
            Some(cause::OUT_OF_MEMORY)
        );
        control.scale = Ok(Scale::Whole);
        control.settle(whole, Some(cause::OUT_OF_MEMORY));
        assert_eq!(control.reverted, None);
    }
}
