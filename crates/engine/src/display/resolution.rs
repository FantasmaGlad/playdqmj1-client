use playdqmj1_gfx::TimingState;

use super::Display;
use super::attempts::Attempts;
use super::scale_costs::ScaleCosts;
use crate::auto_resolution::{AutoResolution, FrameLoad, target_ms};
use crate::cadence::{FrameLimit, FrameRate};
use crate::diagnostics::{Measure, Reading, Words, cause, in_mean};
use crate::format::PictureFormat;
use crate::output::{OutputLimits, OutputMode, effective_quality};
use crate::renderer::Refusal;
use crate::resolution::{Refusals, Resolution, ResolutionReport, Scale};
use crate::screen_rate::USUAL_SCREEN_MS;
use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};
use crate::stable_rate::StableRate;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    pub period_ms: f32,
    pub cpu_ms: Reading,
    pub idle_ms: f32,
    pub blocked_ms: f32,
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

#[derive(Debug, Clone, Copy)]
pub(super) struct Drawn {
    pub(super) sizes: [Option<(u32, u32)>; 2],
    pub(super) samples: u32,
}

#[derive(Debug)]
pub(super) struct ResolutionControl {
    auto: AutoResolution,
    pub(super) refusals: Refusals,
    conditions: Option<Conditions>,
    costs: ScaleCosts,
    pace: Option<Pace>,
    refresh_hz: Reading,
    readings: u64,
    target_ms: Reading,
    pub(super) scale: Result<Scale, &'static str>,
    kept: Resolution,
    reverted: Option<Resolution>,
    lowered: Option<(Scale, Scale)>,
    pub(super) attempts: Attempts,
    chosen: Option<Resolution>,
    stable: StableRate,
    stable_gap: Option<&'static str>,
    floor_ms: f32,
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
            attempts: Attempts::default(),
            chosen: None,
            stable: StableRate::default(),
            stable_gap: Some(cause::NO_FRAME),
            floor_ms: USUAL_SCREEN_MS,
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
        self.stable.rearm();
        self.costs = ScaleCosts::default();
        if known.sizes != conditions.sizes || known.quality != conditions.quality {
            self.ask_again();
        }
    }

    fn ask_again(&mut self) {
        self.refusals = Refusals::default();
        self.attempts.reset();
    }

    fn follow_choice(&mut self, chosen: Resolution) {
        let known = self.chosen.replace(chosen);
        let is_abandoned = self.refusals.refuses(Resolution::Fixed(Scale::Half));
        if is_abandoned && known.is_some_and(|known| known != chosen) {
            self.ask_again();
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
        match self.scale {
            Ok(scale) => self.costs.record(Some(scale), triangles, ms),
            Err(cause::CONSOLE_PICTURE) => self.costs.record(None, triangles, ms),
            Err(_) => {}
        }
        Some(ms)
    }

    fn load(&mut self, gpu_ms: Option<f32>, timing: TimingState) -> Option<FrameLoad> {
        let pace = self.pace.take()?;
        Some(FrameLoad {
            period_ms: pace.period_ms,
            cpu_ms: in_mean(pace.cpu_ms).ok(),
            gpu_ms,
            idle_ms: pace.idle_ms,
            blocked_ms: pace.blocked_ms,
            is_gpu_due: answers(timing),
        })
    }

    fn steer(&mut self, load: Option<FrameLoad>) {
        match (self.target_ms, load) {
            (Ok(target_ms), Some(load)) => self.auto.observe(target_ms, load),
            (Err(cause::CONSOLE_PICTURE) | Ok(_), _) => {}
            (Err(_), _) => self.auto.reset(),
        }
    }

    fn hold(&mut self, settings: Settings, follows_screen: bool, load: Option<FrameLoad>) {
        self.floor_ms = self.refresh_hz.map_or(USUAL_SCREEN_MS, |hz| 1_000.0 / hz);
        self.stable_gap = if settings.limit != FrameLimit::Stable {
            Some(cause::OTHER_LIMIT)
        } else if follows_screen || settings.vsync == VsyncMode::Auto {
            Some(cause::FOLLOWS_SCREEN)
        } else {
            None
        };
        let is_lowered = self.target_ms.is_ok() && self.auto.scale() < Scale::Whole;
        if self.stable_gap.is_some() || is_lowered {
            self.stable.wait_at_the_floor();
        } else if let Some(load) = load {
            self.stable.observe(self.floor_ms, load);
        }
    }

    fn held(&self) -> Measure<FrameRate> {
        match self.stable_gap {
            Some(cause) => Err(cause),
            None => self.stable.rate(self.floor_ms).ok_or(cause::NOT_FINITE),
        }
    }

    pub(super) fn refused(
        &mut self,
        chosen: Resolution,
        refusal: Refusal,
        drawn: &Drawn,
    ) -> Option<String> {
        let OutputMode::Window { samples, scale } = refusal.asked.mode else {
            return None;
        };
        let size = drawn.sizes[refusal.asked.window.index()];
        if size != Some(refusal.asked.size) || samples != drawn.samples {
            return None;
        }
        self.refusals.refuse(scale, refusal.cause);
        let was_abandoned = self.attempts.are_abandoned();
        if chosen == Resolution::Fixed(scale) && self.kept != chosen {
            self.reverted = Some(self.kept);
        }
        if scale == Scale::Half {
            self.attempts.fail();
        }
        if was_abandoned {
            return None;
        }
        let cause = Words(refusal.cause);
        let next = if self.attempts.are_abandoned() {
            ", no scene for now, retried every minute or when a setting or the window changes"
        } else {
            ""
        };
        let label = scale.label();
        Some(format!(
            "resolution {label} refused by the gpu: {cause}{next}"
        ))
    }

    pub(super) fn created(&mut self, chosen: Resolution, mode: OutputMode, is_creating: bool) {
        if is_creating {
            return;
        }
        if let OutputMode::Window { scale, .. } = mode {
            self.refusals.allow(scale);
        }
        if !self.refusals.refuses(chosen) {
            self.kept = chosen;
        }
        if matches!(mode, OutputMode::Window { .. }) {
            if self.attempts.are_abandoned() {
                self.refusals = Refusals::default();
            }
            self.attempts.reset();
        }
    }

    fn needs_gpu(&self) -> bool {
        let is_aimed = self.target_ms.is_ok() || self.auto.is_blind();
        let lowers = is_aimed && self.auto.needs_gpu();
        let is_screen_unknown = self.refresh_hz == Err(cause::PENDING);
        lowers || self.stable_gap.is_none() || is_screen_unknown
    }

    fn wanted(&self, settings: Settings) -> Scale {
        match settings.resolution {
            Resolution::Fixed(scale) => scale,
            Resolution::Auto => self.auto.scale(),
        }
    }
}

const fn answers(state: TimingState) -> bool {
    match state {
        TimingState::Unsupported | TimingState::Failed => false,
        TimingState::Idle | TimingState::Pending | TimingState::Measured => true,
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
            stable: control.held(),
            is_gpu_timed: control.stable.is_gpu_timed(),
            gaps: Scale::ALL.map(gap),
            gpu_ms: control.costs.ms(),
            console_gpu_ms: control.costs.console_ms(),
        }
    }

    pub fn limit(&self, settings: Settings) -> FrameLimit {
        match self.resolution.held() {
            Ok(rate) if settings.limit == FrameLimit::Stable => FrameLimit::Rate(rate),
            _ => settings.limit,
        }
    }

    pub(super) fn needs_gpu_for_pace(&self) -> bool {
        self.resolution.needs_gpu()
    }

    pub(super) fn scale_for(&self, settings: Settings, limits: OutputLimits) -> Scale {
        let control = &self.resolution;
        let wanted = control.wanted(settings);
        control.refusals.granted(wanted, limits, self.sizes())
    }

    pub(super) fn choose_mode(&mut self, settings: Settings, limits: OutputLimits) -> OutputMode {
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
        control.follow(conditions);
        control.follow_choice(settings.resolution);
        let gpu_ms = control.reading(readings, last_ms, self.drawn_triangles);
        if gpu_ms.is_some() {
            control.auto.see();
        }
        control.target_ms = match settings.resolution {
            _ if quality == QualityPreset::Classic => Err(cause::CONSOLE_PICTURE),
            Resolution::Fixed(_) => Err(cause::FIXED_RESOLUTION),
            Resolution::Auto if state == TimingState::Unsupported => Err(cause::UNSUPPORTED),
            Resolution::Auto if control.auto.is_blind() => Err(cause::PENDING),
            Resolution::Auto => target_ms(settings, follows_screen, control.refresh_hz),
        };
        let load = control.load(gpu_ms, state);
        control.steer(load);
        control.hold(settings, follows_screen, load);
        let mode = self.granted_mode(settings, limits);
        if let Ok(scale) = self.resolution.scale {
            self.tell_lowered(settings, limits, scale);
        }
        mode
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
}

#[cfg(test)]
mod tests {
    use playdqmj1_gfx::wgpu;

    use super::*;
    use crate::display::attempts::REST_MS;
    use crate::display::software;
    use crate::layout::Window;
    use crate::renderer::Asked;
    use crate::scene::Overlays;
    use crate::settings::SettingChange;

    const LIMITS: OutputLimits = OutputLimits {
        multisampling: true,
        max_texture_size: 8_192,
    };
    const SIZES: [Option<(u32, u32)>; 2] = [Some((640, 480)), None];
    const DRAWN: Drawn = Drawn {
        sizes: SIZES,
        samples: 1,
    };
    const WHOLE: Resolution = Resolution::Fixed(Scale::Whole);
    const DOUBLE: Resolution = Resolution::Fixed(Scale::Double);

    const fn window(scale: Scale) -> OutputMode {
        OutputMode::Window { samples: 1, scale }
    }

    const fn refusal(scale: Scale) -> Refusal {
        Refusal {
            asked: Asked {
                window: Window::Main,
                size: (640, 480),
                mode: window(scale),
            },
            cause: cause::OUT_OF_MEMORY,
        }
    }

    #[test]
    fn a_value_refused_at_its_creation_returns_to_the_one_before() {
        let mut control = ResolutionControl::default();
        control.created(WHOLE, window(Scale::Whole), false);
        let refused = control.refused(DOUBLE, refusal(Scale::Double), &DRAWN);
        assert_eq!(
            refused.as_deref(),
            Some("resolution 200% refused by the gpu: out of memory")
        );
        control.created(DOUBLE, window(Scale::OneAndHalf), false);
        assert_eq!(control.kept, WHOLE);
        let mut display = Display {
            resolution: control,
            ..Display::closed(software::CONFIG, &software::atlas())
        };
        assert_eq!(display.take_reverted(), Some(WHOLE));
        assert_eq!(display.take_reverted(), None);
        let mut control = display.resolution;
        let gap = |control: &ResolutionControl, scale| control.refusals.gap(scale, LIMITS, SIZES);
        assert_eq!(gap(&control, Scale::Double), Some(cause::OUT_OF_MEMORY));
        control.refused(WHOLE, refusal(Scale::Whole), &DRAWN);
        assert_eq!(control.reverted, None);
    }

    #[test]
    fn a_value_is_kept_only_once_the_card_has_answered() {
        let mut control = ResolutionControl::default();
        control.created(WHOLE, window(Scale::Whole), false);
        control.created(DOUBLE, window(Scale::Double), true);
        assert_eq!(control.kept, WHOLE);
        control.refused(DOUBLE, refusal(Scale::Double), &DRAWN);
        assert_eq!(control.reverted, Some(WHOLE));
    }

    #[test]
    fn a_late_answer_is_charged_to_the_scale_it_was_asked_for() {
        let half = Resolution::Fixed(Scale::Half);
        let mut control = ResolutionControl {
            scale: Ok(Scale::Half),
            ..ResolutionControl::default()
        };
        control.created(WHOLE, window(Scale::Whole), false);
        assert!(
            control
                .refused(half, refusal(Scale::Double), &DRAWN)
                .is_some()
        );
        assert_eq!(control.reverted, None);
        assert!(control.refusals.refuses(DOUBLE) && !control.refusals.refuses(half));
        for drawn in [
            Drawn {
                sizes: [Some((320, 240)), None],
                ..DRAWN
            },
            Drawn {
                samples: 4,
                ..DRAWN
            },
        ] {
            let late = control.refused(WHOLE, refusal(Scale::Whole), &drawn);
            assert_eq!((late, control.reverted), (None, None));
            assert!(!control.refusals.refuses(WHOLE));
        }
    }

    fn refuse_every_scale(control: &mut ResolutionControl) -> Vec<String> {
        let scales = Scale::ALL.into_iter().rev();
        let told = scales.map(|scale| control.refused(Resolution::Auto, refusal(scale), &DRAWN));
        told.flatten().collect()
    }

    #[test]
    fn a_card_that_refuses_every_scale_is_asked_less_and_less_then_once_a_minute() {
        let mut control = ResolutionControl::default();
        let (mut asked, mut told) = (Vec::new(), Vec::new());
        for frame in 0..60_000u32 {
            control.attempts.wait(16.0);
            if control.attempts.is_due() {
                asked.push(frame);
                told.push(refuse_every_scale(&mut control));
            }
        }
        let minute = (REST_MS / 16.0) as u32;
        assert!(asked[12] < 1_700, "{asked:?}");
        assert!(asked[13] - asked[12] == minute && asked[14] - asked[13] == minute);
        assert_eq!(
            asked.len(),
            13 + (60_000 - asked[12] as usize) / minute as usize
        );
        let lines: Vec<&String> = told.iter().flatten().collect();
        assert_eq!(lines.len(), 13 * Scale::ALL.len());
        let abandoned = lines
            .iter()
            .filter(|line| line.contains("no scene for now"));
        assert_eq!(abandoned.count(), 1);
        assert!(lines[lines.len() - 1].ends_with(
            "no scene for now, retried every minute or when a setting or the window changes"
        ));
        control.created(Resolution::Auto, window(Scale::Half), false);
        control.attempts.wait(16.0);
        assert!(control.attempts.is_due());
        assert!(!control.refusals.refuses(Resolution::Fixed(Scale::Half)));
    }

    #[test]
    fn a_card_that_draws_again_after_it_was_abandoned_is_asked_for_every_scale() {
        let half = window(Scale::Half);
        let mut control = ResolutionControl::default();
        control.created(DOUBLE, window(Scale::Double), false);
        control.refused(WHOLE, refusal(Scale::Whole), &DRAWN);
        control.created(WHOLE, half, false);
        assert!(control.refusals.refuses(WHOLE));
        for _ in 0..13 {
            refuse_every_scale(&mut control);
        }
        control.created(WHOLE, half, true);
        assert!(control.refusals.refuses(WHOLE));
        control.created(WHOLE, half, false);
        for scale in Scale::ALL {
            assert!(!control.refusals.refuses(Resolution::Fixed(scale)));
        }
        assert_eq!(control.kept, DOUBLE);
        control.refused(WHOLE, refusal(Scale::Whole), &DRAWN);
        control.created(WHOLE, half, false);
        assert!(control.refusals.refuses(WHOLE));
    }

    #[test]
    fn a_choice_of_the_player_asks_an_abandoned_card_again() {
        let mut control = ResolutionControl::default();
        control.follow_choice(Resolution::Auto);
        control.refused(Resolution::Auto, refusal(Scale::Double), &DRAWN);
        control.follow_choice(WHOLE);
        assert!(control.refusals.refuses(DOUBLE));
        for _ in 0..13 {
            refuse_every_scale(&mut control);
        }
        control.follow_choice(WHOLE);
        assert!(!control.attempts.is_due() && control.refusals.refuses(WHOLE));
        control.follow_choice(Resolution::Auto);
        assert!(control.attempts.is_due() && !control.refusals.refuses(WHOLE));
    }

    #[test]
    fn the_wait_of_a_refused_card_passes_with_the_images() {
        let mut display = Display::closed(software::CONFIG, &software::atlas());
        for _ in 0..3 {
            refuse_every_scale(&mut display.resolution);
        }
        display.acquire(40.0);
        assert!(!display.resolution.attempts.is_due());
        display.acquire(200.0);
        assert!(display.resolution.attempts.is_due());
    }

    #[test]
    fn a_card_that_cannot_answer_is_not_awaited() {
        for (state, expected) in [
            (TimingState::Unsupported, false),
            (TimingState::Failed, false),
            (TimingState::Idle, true),
            (TimingState::Pending, true),
            (TimingState::Measured, true),
        ] {
            let mut control = ResolutionControl {
                pace: Some(Pace {
                    period_ms: 16.0,
                    cpu_ms: Ok(1.0),
                    idle_ms: 0.0,
                    blocked_ms: 0.0,
                }),
                ..ResolutionControl::default()
            };
            let load = control.load(None, state);
            assert_eq!(load.map(|load| load.is_gpu_due), Some(expected));
        }
    }

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn auto_that_lost_the_card_says_so_and_starts_again_with_its_answer() -> Result<(), String> {
        let mut display = software::display((64, 48))?;
        let limits = display.limits().ok_or("device")?;
        let auto = Settings::default().with(SettingChange::Vsync(VsyncMode::Unlocked));
        display.set_refresh_hz(Ok(50.0));
        display.choose_mode(auto, limits);
        assert!(!display.needs_gpu_for_pace());
        let load = |gpu_ms| FrameLoad {
            period_ms: 30.0,
            cpu_ms: Some(0.5),
            gpu_ms,
            ..FrameLoad::default()
        };
        let control = &mut display.resolution;
        while control.auto.scale() == Scale::Whole {
            control.steer(Some(load(Some(28.0))));
        }
        while !control.auto.is_blind() {
            control.steer(Some(load(None)));
        }
        display.choose_mode(auto, limits);
        assert_eq!(display.resolution().target_ms, Err(cause::PENDING));
        assert_eq!(display.resolution().scale, Ok(Scale::Whole));
        assert!(display.needs_gpu_for_pace());
        let scene = software::empty_scene();
        for _ in 0..100 {
            if !display.resolution.auto.is_blind() {
                break;
            }
            display.acquire(16.0);
            display.render(&scene, auto, Overlays::default());
            let ctx = display.context().ok_or("device")?;
            let polled = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            polled.map_err(|err| err.to_string())?;
        }
        assert_eq!(display.resolution().target_ms, Ok(20.0));
        assert!(!display.needs_gpu_for_pace());
        Ok(())
    }

    const fn conditions(size: (u32, u32), display: DisplayMode) -> Conditions {
        Conditions {
            sizes: [Some(size), None],
            display,
            format: PictureFormat::Auto,
            quality: QualityPreset::High,
            vsync: VsyncMode::Unlocked,
            limit: FrameLimit::Unlimited,
        }
    }

    #[test]
    fn a_refusal_lasts_until_the_window_changes_its_size() {
        let mut control = ResolutionControl::default();
        control.follow(conditions((640, 480), DisplayMode::Adaptive));
        control.refused(WHOLE, refusal(Scale::Double), &DRAWN);
        control.follow(conditions((640, 480), DisplayMode::SplitScreen));
        assert!(control.refusals.refuses(DOUBLE));
        control.follow(conditions((640, 479), DisplayMode::SplitScreen));
        assert!(!control.refusals.refuses(DOUBLE));
    }

    #[test]
    fn the_times_are_forgotten_when_the_display_or_the_quality_changes() {
        for change in [
            SettingChange::Display(DisplayMode::SplitScreen),
            SettingChange::Quality(QualityPreset::High),
        ] {
            let mut display = Display::closed(software::CONFIG, &software::atlas());
            let settings = Settings::default();
            display.choose_mode(settings, LIMITS);
            for _ in 0..20 {
                let costs = &mut display.resolution.costs;
                costs.record(Some(Scale::Whole), [Some(900), None], 4.0);
            }
            let whole = |display: &Display| display.resolution.costs.ms()[Scale::Whole.index()];
            display.choose_mode(settings, LIMITS);
            assert_eq!(whole(&display), Some(4.0));
            display.choose_mode(settings.with(change), LIMITS);
            assert_eq!(whole(&display), None, "{change:?}");
        }
    }

    #[test]
    fn a_lost_device_forgets_its_refusals_and_keeps_the_value_of_the_player() {
        let mut control = ResolutionControl::default();
        control.created(WHOLE, window(Scale::Whole), false);
        control.refused(DOUBLE, refusal(Scale::Double), &DRAWN);
        control.forget_device();
        assert!(!control.refusals.refuses(DOUBLE));
        control.refused(DOUBLE, refusal(Scale::Double), &DRAWN);
        assert_eq!(control.reverted, Some(WHOLE));
    }

    #[test]
    fn the_gpu_is_timed_for_the_stable_rate_even_when_the_resolution_rests() {
        let mut control = ResolutionControl::default();
        assert!(!control.needs_gpu());
        let settings = Settings {
            limit: FrameLimit::Stable,
            vsync: VsyncMode::Unlocked,
            ..Settings::default()
        };
        control.hold(settings, false, None);
        assert!(control.needs_gpu());
        control.hold(Settings::default(), false, None);
        assert!(!control.needs_gpu());
        control.refresh_hz = Err(cause::PENDING);
        assert!(control.needs_gpu());
    }

    #[test]
    fn a_changed_setting_lets_the_resolution_settle_again() {
        let load = FrameLoad {
            period_ms: 30.0,
            cpu_ms: Some(0.5),
            gpu_ms: Some(28.0),
            ..FrameLoad::default()
        };
        let lowered = |change: Option<DisplayMode>| {
            let mut control = ResolutionControl {
                target_ms: Ok(20.0),
                ..ResolutionControl::default()
            };
            control.follow(conditions((640, 480), DisplayMode::Adaptive));
            let mut frames = 0;
            while control.auto.scale() == Scale::Whole && frames < 1_000 {
                if frames == 25 {
                    let display = change.unwrap_or_default();
                    control.follow(conditions((640, 480), display));
                }
                control.steer(Some(load));
                frames += 1;
            }
            frames
        };
        assert_eq!(lowered(Some(DisplayMode::SplitScreen)), lowered(None) + 25);
    }

    #[test]
    fn the_console_picture_has_a_time_of_its_own() {
        let mut control = ResolutionControl::default();
        let mut run = |scale, ms| {
            control.scale = scale;
            for _ in 0..20 {
                control.reading(control.readings + 1, Some(ms), [Some(900), None]);
            }
            let whole = control.costs.ms()[Scale::Whole.index()];
            (control.costs.console_ms(), whole)
        };
        assert_eq!(run(Err(cause::NO_FRAME), 9.0), (None, None));
        assert_eq!(run(Err(cause::CONSOLE_PICTURE), 0.5), (Some(0.5), None));
        assert_eq!(run(Ok(Scale::Whole), 4.0), (Some(0.5), Some(4.0)));
    }

    #[test]
    fn the_stable_rate_waits_at_the_floor_until_the_resolution_is_whole() {
        let settings = Settings {
            limit: FrameLimit::Stable,
            vsync: VsyncMode::Unlocked,
            ..Settings::default()
        };
        let mut control = ResolutionControl {
            refresh_hz: Ok(50.0),
            target_ms: Ok(20.0),
            ..ResolutionControl::default()
        };
        let load = |period_ms, gpu_ms| FrameLoad {
            period_ms,
            cpu_ms: Some(0.5),
            gpu_ms: Some(gpu_ms),
            ..FrameLoad::default()
        };
        for _ in 0..200 {
            let gpu_ms = 28.0 * control.auto.scale().pixels();
            control.steer(Some(load(30.0, gpu_ms)));
            control.hold(settings, false, Some(load(30.0, gpu_ms)));
        }
        assert!(control.auto.scale() < Scale::Whole);
        let rate = |control: &ResolutionControl| control.held().map(FrameRate::per_second);
        for _ in 0..1_000 {
            control.hold(settings, false, Some(load(20.0, 1.0)));
        }
        assert_eq!(rate(&control), Ok(50));
        control.auto.reset();
        for _ in 0..1_000 {
            control.hold(settings, false, Some(load(20.0, 1.0)));
        }
        assert!(rate(&control).is_ok_and(|rate| (700..=800).contains(&rate)));
        control.hold(settings, true, None);
        assert_eq!(rate(&control), Err(cause::FOLLOWS_SCREEN));
        let locked = Settings {
            vsync: VsyncMode::Auto,
            ..settings
        };
        control.hold(settings, false, None);
        assert_eq!(rate(&control), Ok(50));
        control.hold(locked, false, None);
        assert_eq!(rate(&control), Err(cause::FOLLOWS_SCREEN));
        control.hold(Settings::default(), false, None);
        assert_eq!(rate(&control), Err(cause::OTHER_LIMIT));
    }
}
