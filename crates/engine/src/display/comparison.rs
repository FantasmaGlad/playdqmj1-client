use playdqmj1_gfx::{FRAME_LATENCY, FilterMode, ModelId, TimingState};

use super::Display;
use crate::comparison::Comparison;
use crate::diagnostics::{
    Costs, LineCosts, MAX_COMPARED_VALUES, Measure, OptionCost, Reading, cause,
};
use crate::format::PictureFormat;
use crate::layout::{Window, screen_layout};
use crate::output::{
    DrawnPicture, OutputMode, Sizing, effective_quality, filter_of, output_mode, scene_passes,
};
use crate::renderer::WindowFrame;
use crate::resolution::Scale;
use crate::scene::Scene;
use crate::settings::{DisplayMode, SettingKind, Settings, ValueId};
use crate::stopwatch::Stopwatch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Candidate {
    screens: (DisplayMode, PictureFormat),
    mode: OutputMode,
    filter: FilterMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Conditions {
    models: Vec<ModelId>,
    sizes: [Option<(u32, u32)>; 2],
    other: ValueId,
    format: PictureFormat,
    scale: Option<Scale>,
}

impl Conditions {
    fn draw_the_same(&self, other: &Self) -> bool {
        let drawn = |c: &Self| (c.sizes, c.other, c.format);
        self.models == other.models && drawn(self) == drawn(other)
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

impl Display {
    pub fn set_stopwatch(&mut self, stopwatch: Stopwatch) {
        self.comparisons.stopwatch = Some(stopwatch);
    }

    pub fn now_ms(&self) -> Option<f64> {
        self.comparisons.stopwatch.as_ref().map(Stopwatch::now_ms)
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
            format: settings.format,
            scale: self.limits().map(|limits| self.scale_for(settings, limits)),
        }
    }

    fn collect_samples(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let running = &mut self.comparisons.running;
        renderer.collect_rehearsals(|label, ms| {
            if let (Some(running), Ok(index)) = (running.as_mut(), usize::try_from(label)) {
                running.comparison.timed(index, ms);
            }
        });
    }

    fn start(
        &self,
        kind: SettingKind,
        settings: Settings,
        conditions: Conditions,
    ) -> Option<Running> {
        let limits = self.limits()?;
        let scale = self.scale_for(settings, limits);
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
                screens: (settings.display, settings.format),
                mode: output_mode(quality, limits, Sizing::Fixed(scale)),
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
        if window == Window::Secondary && candidate.screens.0 != DisplayMode::DualWindow {
            return None;
        }
        let (width, height) = self.slot(window).surface()?.size();
        Some(WindowFrame {
            window,
            size: (width, height),
            scene,
            layout: screen_layout(candidate.screens, window, (width, height)),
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
        };
        self.comparisons
            .publish(running.kind, Some((running.conditions, line)));
        self.stop_comparison();
    }
}
