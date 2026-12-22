use playdqmj1_gfx::{FRAME_LATENCY, FilterMode, ModelId, TimingState};

use super::Display;
use crate::comparison::Comparison;
use crate::diagnostics::{
    Costs, LineCosts, MAX_COMPARED_VALUES, Measure, OptionCost, Reading, cause,
};
use crate::layout::{Window, screen_layout};
use crate::output::{DrawnPicture, OutputMode, effective_quality, output_mode, scene_passes};
use crate::renderer::{Renderer, WindowFrame};
use crate::scene::Scene;
use crate::settings::{DisplayMode, QualityPreset, SettingKind, Settings};
use crate::stopwatch::Stopwatch;
use crate::supersampling::Load;

const TRIAL: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidate {
    display: DisplayMode,
    mode: OutputMode,
    filter: FilterMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Conditions {
    models: Vec<ModelId>,
    sizes: [Option<(u32, u32)>; 2],
    other: &'static str,
    supersampling: bool,
}

impl Conditions {
    fn draw_the_same(&self, other: &Self) -> bool {
        (&self.models, self.sizes, self.other) == (&other.models, other.sizes, other.other)
    }
}

#[derive(Debug)]
struct Running {
    kind: SettingKind,
    conditions: Conditions,
    candidates: Vec<Candidate>,
    values: [Option<Measure<usize>>; MAX_COMPARED_VALUES],
    comparison: Comparison,
}

#[derive(Debug, Default)]
pub(super) struct Comparisons {
    wanted: Option<SettingKind>,
    stopwatch: Option<Stopwatch>,
    costs: Costs,
    measured: [Option<Conditions>; SettingKind::COMPARED.len()],
    running: Option<Running>,
    trial_readings: u64,
    undrawn: u32,
}

impl Comparisons {
    pub(super) fn reset(&mut self) {
        self.costs = Costs::default();
        self.measured = Default::default();
        self.running = None;
    }

    fn measured(&mut self, kind: SettingKind) -> Option<&mut Option<Conditions>> {
        let index = SettingKind::COMPARED.iter().position(|k| *k == kind)?;
        self.measured.get_mut(index)
    }

    fn publish(&mut self, kind: SettingKind, line: Option<(Conditions, LineCosts)>) {
        let (conditions, costs) = line.unzip();
        if let Some(slot) = self.costs.line_mut(kind) {
            *slot = costs;
        }
        if let Some(slot) = self.measured(kind) {
            *slot = conditions;
        }
    }

    fn is_measured(&mut self, kind: SettingKind, conditions: &Conditions) -> bool {
        let Some(Some(measured)) = self.measured(kind) else {
            return false;
        };
        let current = measured == conditions;
        if !measured.draw_the_same(conditions) {
            self.publish(kind, None);
        }
        current
    }
}

pub(super) const fn filter_of(quality: QualityPreset) -> FilterMode {
    match quality {
        QualityPreset::Classic => FilterMode::NearestDs,
        QualityPreset::High => FilterMode::LinearSmooth,
        QualityPreset::Ultra => FilterMode::Detailed,
    }
}

impl Display {
    pub fn set_stopwatch(&mut self, stopwatch: Stopwatch) {
        self.comparisons.stopwatch = Some(stopwatch);
    }

    pub fn compare(&mut self, wanted: Option<SettingKind>) {
        self.comparisons.wanted = wanted.filter(|kind| SettingKind::COMPARED.contains(kind));
    }

    pub const fn costs(&self) -> &Costs {
        &self.comparisons.costs
    }

    pub(super) fn stop_comparison(&mut self) {
        self.comparisons.running = None;
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.end_rehearsals();
        }
    }

    pub(super) fn wait_to_compare(&mut self) {
        self.comparisons.undrawn = self.comparisons.undrawn.saturating_add(1);
        if self.comparisons.undrawn > FRAME_LATENCY {
            self.stop_comparison();
        }
    }

    pub(super) fn continue_comparison(&mut self, scene: &Scene, settings: Settings) {
        self.comparisons.undrawn = 0;
        let wanted = self.comparisons.wanted;
        if scene.instances.is_empty() {
            self.comparisons.reset();
        }
        let Some(kind) = wanted.filter(|_| !scene.instances.is_empty()) else {
            self.stop_comparison();
            return;
        };
        if !self.missing.is_empty() {
            return;
        }
        self.collect_samples();
        let conditions = self.conditions(kind, scene, settings);
        let measured = self.comparisons.is_measured(kind, &conditions);
        if self.needs_trial(kind, settings) {
            if effective_quality(settings) != QualityPreset::Ultra {
                self.try_supersampling(scene, settings);
            }
            return;
        }
        if measured {
            self.stop_comparison();
            return;
        }
        let running = self.comparisons.running.as_ref();
        if running.is_none_or(|r| r.kind != kind || r.conditions != conditions) {
            self.stop_comparison();
            self.comparisons.publish(kind, None);
            self.comparisons.running = self.start(kind, settings, conditions);
        }
        self.draw_candidate(scene);
        self.finish_comparison(scene);
    }

    fn conditions(&self, kind: SettingKind, scene: &Scene, settings: Settings) -> Conditions {
        let other = match kind {
            SettingKind::Display => SettingKind::Quality,
            _ => SettingKind::Display,
        };
        Conditions {
            models: scene.instances.iter().map(|i| i.model).collect(),
            sizes: self.sizes(),
            other: settings.value_id(other),
            supersampling: self.supersampling.is_on(),
        }
    }

    pub(super) fn load(&self) -> Load {
        let drawn = self.drawn_triangles.into_iter().flatten();
        Load {
            sizes: self.sizes(),
            triangles: drawn.reduce(u32::saturating_add),
        }
    }

    fn needs_trial(&self, kind: SettingKind, settings: Settings) -> bool {
        let changes = kind.changes().iter();
        let mut qualities = changes.map(|change| effective_quality(settings.with(*change)));
        qualities.any(|quality| quality == QualityPreset::Ultra)
            && self.can_supersample()
            && !self.supersampling.is_settled(self.load())
    }

    fn can_supersample(&self) -> bool {
        let timing = self.gpu_timing();
        timing.is_some_and(|timing| timing != TimingState::Unsupported) && self.fits_supersampling()
    }

    fn supersampling_gap(&self) -> Option<&'static str> {
        if !self.fits_supersampling() {
            Some(cause::PICTURE_TOO_LARGE)
        } else if !self.can_supersample() {
            Some(cause::UNSUPPORTED)
        } else if self.supersampling.has_failed() {
            Some(cause::FAILED)
        } else {
            (!self.supersampling.is_on()).then_some(cause::OVER_GPU_BUDGET)
        }
    }

    fn collect_samples(&mut self) {
        let load = self.load();
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let Comparisons {
            running,
            trial_readings,
            ..
        } = &mut self.comparisons;
        renderer.collect_rehearsals(|label, ms| {
            if label == TRIAL {
                *trial_readings += 1;
                self.supersampling.observe(load, *trial_readings, ms.ok());
            } else if let (Some(running), Ok(index)) = (running.as_mut(), usize::try_from(label)) {
                running.comparison.timed(index, ms);
            }
        });
    }

    fn try_supersampling(&mut self, scene: &Scene, settings: Settings) {
        self.comparisons.running = None;
        let load = self.load();
        if !self.supersampling.is_trying(load) {
            let seen = self.comparisons.trial_readings;
            self.supersampling.observe(load, seen, None);
        }
        let Some(limits) = self.renderer.as_ref().map(Renderer::limits) else {
            return;
        };
        let candidate = Candidate {
            display: settings.display,
            mode: output_mode(QualityPreset::Ultra, limits, self.supersampling.is_on()),
            filter: filter_of(QualityPreset::Ultra),
        };
        self.rehearse(scene, candidate, TRIAL);
    }

    fn start(
        &self,
        kind: SettingKind,
        settings: Settings,
        conditions: Conditions,
    ) -> Option<Running> {
        let limits = self.renderer.as_ref()?.limits();
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut values = [None; MAX_COMPARED_VALUES];
        for (value, change) in values.iter_mut().zip(kind.changes()) {
            let settings = settings.with(*change);
            if settings.display == DisplayMode::DualWindow && self.secondary.surface().is_none() {
                *value = Some(Err(cause::NO_WINDOW));
                continue;
            }
            let quality = effective_quality(settings);
            let candidate = Candidate {
                display: settings.display,
                mode: output_mode(quality, limits, self.supersampling.is_on()),
                filter: filter_of(quality),
            };
            let known = candidates.iter().position(|other| *other == candidate);
            *value = Some(Ok(known.unwrap_or(candidates.len())));
            if known.is_none() {
                candidates.push(candidate);
            }
        }
        Some(Running {
            kind,
            conditions,
            comparison: Comparison::new(candidates.len()),
            candidates,
            values,
        })
    }

    fn draw_candidate(&mut self, scene: &Scene) {
        let running = self.comparisons.running.as_ref();
        let next = running.and_then(|running| {
            let index = running.comparison.next()?;
            Some((index, *running.candidates.get(index)?))
        });
        let Some((index, candidate)) = next else {
            return;
        };
        let Some(cpu_ms) = self.rehearse(scene, candidate, index as u64) else {
            return;
        };
        let untimed = self.gpu_timing() == Some(TimingState::Unsupported);
        if let Some(running) = self.comparisons.running.as_mut() {
            running.comparison.drawn(index, cpu_ms);
            if untimed {
                running.comparison.timed(index, Err(cause::UNSUPPORTED));
            }
        }
    }

    fn window_frame<'a>(
        &self,
        scene: &'a Scene,
        candidate: Candidate,
        window: Window,
    ) -> Option<WindowFrame<'a>> {
        if window == Window::Secondary && candidate.display != DisplayMode::DualWindow {
            return None;
        }
        let (width, height) = self.slot(window).surface()?.size();
        Some(WindowFrame {
            window,
            size: (width, height),
            scene,
            layout: screen_layout(candidate.display, window, width, height),
            mode: candidate.mode,
            filter: candidate.filter,
            overlay: &[],
        })
    }

    fn rehearse(&mut self, scene: &Scene, candidate: Candidate, label: u64) -> Option<Reading> {
        let frames: Vec<WindowFrame<'_>> = Window::ALL
            .into_iter()
            .filter_map(|window| self.window_frame(scene, candidate, window))
            .collect();
        let stopwatch = self.comparisons.stopwatch.as_ref();
        let renderer = self.renderer.as_mut()?;
        renderer.rehearse(&frames, label, stopwatch)
    }

    fn picture_of(&self, scene: &Scene, candidate: Candidate) -> Option<DrawnPicture> {
        let frame = self.window_frame(scene, candidate, Window::Main)?;
        let passes = scene_passes(frame.mode, frame.size, frame.layout, scene.cameras);
        DrawnPicture::of(&passes)
    }

    fn finish_comparison(&mut self, scene: &Scene) {
        let done = |running: &mut Running| running.comparison.is_done();
        let Some(running) = self.comparisons.running.take_if(done) else {
            return;
        };
        let times = running.comparison.finish();
        let cost = |value: Option<Measure<usize>>| match value? {
            Ok(index) => {
                let (cpu_ms, gpu_ms) = *times.get(index)?;
                let candidate = *running.candidates.get(index)?;
                Some(Ok(OptionCost {
                    cpu_ms,
                    gpu_ms,
                    picture: self.picture_of(scene, candidate)?,
                }))
            }
            Err(cause) => Some(Err(cause)),
        };
        let line = LineCosts {
            values: running.values.map(cost),
            supersampling_gap: self
                .supersampling_gap()
                .filter(|_| running.kind == SettingKind::Quality),
        };
        self.comparisons
            .publish(running.kind, Some((running.conditions, line)));
        self.stop_comparison();
    }
}
