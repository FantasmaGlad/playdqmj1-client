use super::Display;
use super::resolution::Drawn;
use crate::diagnostics::cause;
use crate::layout::{Window, screen_layout};
use crate::output::{
    OutputLimits, OutputMode, effective_quality, filter_of, output_mode, samples_of,
};
use crate::renderer::WindowFrame;
use crate::resolution::{Resolution, Scale};
use crate::scene::Scene;
use crate::settings::{QualityPreset, Settings};

impl Display {
    fn choose_output(&mut self, settings: Settings) -> Option<OutputMode> {
        let renderer = self.renderer.as_ref()?;
        let limits = renderer.limits();
        let quality = effective_quality(settings);
        if quality == QualityPreset::Ultra && !limits.multisampling && !self.multisampling_reported
        {
            self.multisampling_reported = true;
            let format = renderer.format();
            self.events.push(format!(
                "ultra: no 4x multisampling on {format:?}, one sample per pixel"
            ));
        }
        Some(self.choose_mode(settings, limits))
    }

    pub(super) fn ready_mode(&mut self, scene: &Scene, settings: Settings) -> Option<OutputMode> {
        let mut mode = self.choose_output(settings)?;
        for _ in Scale::ALL {
            self.prepare_targets(scene, settings, mode);
            let Some(next) = self.next_mode(settings, mode) else {
                break;
            };
            mode = next;
        }
        self.output = Some(mode);
        Some(mode)
    }

    fn prepare_targets(&mut self, scene: &Scene, settings: Settings, mode: OutputMode) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let windows = [
            (Window::Main, &self.main),
            (Window::Secondary, &self.secondary),
        ];
        for (window, slot) in windows {
            let Some(surface) = slot.surface().filter(|surface| surface.has_frame()) else {
                continue;
            };
            let screens = (settings.display, settings.format);
            renderer.prepare_targets(&WindowFrame {
                window,
                size: surface.size(),
                scene,
                layout: screen_layout(screens, window, surface.size()),
                mode,
                filter: filter_of(effective_quality(settings)),
                overlay: &[],
            });
        }
    }

    fn next_mode(&mut self, settings: Settings, mode: OutputMode) -> Option<OutputMode> {
        let renderer = self.renderer.as_mut()?;
        let (refusals, limits) = (renderer.take_refusals(), renderer.limits());
        let is_creating = renderer.is_creating();
        let drawn = Drawn {
            sizes: self.sizes(),
            samples: samples_of(effective_quality(settings), limits),
        };
        if refusals.is_empty() {
            if !is_creating {
                self.resolution.created(settings.resolution, mode);
            }
            return None;
        }
        for refusal in refusals {
            let event = self
                .resolution
                .refused(settings.resolution, refusal, &drawn);
            self.events.extend(event);
        }
        Some(self.granted_mode(settings, limits)).filter(|next| *next != mode)
    }

    pub(super) fn granted_mode(&mut self, settings: Settings, limits: OutputLimits) -> OutputMode {
        let quality = effective_quality(settings);
        let scale = self.scale_for(settings, limits);
        let mode = output_mode(quality, limits, scale);
        self.resolution.scale = match mode {
            OutputMode::Window { .. } => Ok(scale),
            OutputMode::Classic | OutputMode::Bare => Err(cause::CONSOLE_PICTURE),
        };
        let is_refused = self.resolution.refusals.refuses(Resolution::Fixed(scale));
        if self.resolution.scale.is_ok() && is_refused && !self.resolution.may_create {
            return OutputMode::Bare;
        }
        mode
    }
}
