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
            self.resolution
                .created(settings.resolution, mode, is_creating);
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
        if self.resolution.scale.is_ok() && is_refused && !self.resolution.attempts.is_due() {
            return OutputMode::Bare;
        }
        mode
    }
}

#[cfg(test)]
mod tests {
    use playdqmj1_gfx::wgpu;

    use super::*;
    use crate::display::software::{atlas, display, empty_scene};
    use crate::format::PictureFormat;
    use crate::renderer::Renderer;
    use crate::settings::{DisplayMode, SettingChange};

    const NEVER_A_TARGET: wgpu::TextureFormat = wgpu::TextureFormat::Rgb9e5Ufloat;

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn a_target_the_card_refuses_gives_the_next_scale_and_the_former_value() -> Result<(), String> {
        let window = |scale| OutputMode::Window { samples: 1, scale };
        let mut display = display((64, 48))?;
        let limits = display.limits().ok_or("device")?;
        let size = (limits.max_texture_size / 2 + 8, 4);
        display.resize(Window::Main, size.0, size.1);
        let scene = empty_scene();
        let ask = |display: &mut Display, mode| {
            let layout = screen_layout(
                (DisplayMode::Adaptive, PictureFormat::Auto),
                Window::Main,
                size,
            );
            if let Some(renderer) = display.renderer.as_mut() {
                renderer.prepare_targets(&WindowFrame {
                    window: Window::Main,
                    size,
                    scene: &scene,
                    layout,
                    mode,
                    filter: filter_of(QualityPreset::High),
                    overlay: &[],
                });
            }
        };
        ask(&mut display, window(Scale::Whole));
        let kept = display.next_mode(at(Scale::Whole), window(Scale::Whole));
        assert_eq!(kept, None);
        ask(&mut display, window(Scale::Double));
        let next = display.next_mode(at(Scale::Double), window(Scale::Double));
        assert_eq!(next, Some(window(Scale::OneAndHalf)));
        ask(&mut display, window(Scale::OneAndHalf));
        let settled = display.next_mode(at(Scale::Double), window(Scale::OneAndHalf));
        assert_eq!(settled, None);
        let former = Resolution::Fixed(Scale::Whole);
        assert_eq!(display.take_reverted(), Some(former));
        let report = display.resolution();
        assert_eq!(report.scale, Ok(Scale::OneAndHalf));
        assert_eq!(
            report.gap(at(Scale::Double).resolution),
            Some(cause::REFUSED)
        );
        let events = display.take_events();
        assert_eq!(events[0], "resolution 200% refused by the gpu: refused");
        assert!(events[1].starts_with("gpu error: "), "{events:?}");
        assert_eq!(events.len(), 2, "{events:?}");
        Ok(())
    }

    fn at(scale: Scale) -> Settings {
        Settings::default()
            .with(SettingChange::Quality(QualityPreset::High))
            .with(SettingChange::Resolution(Resolution::Fixed(scale)))
    }

    fn refused(display: &mut Display) -> Vec<String> {
        let told = display.take_events().into_iter();
        let told = told.filter(|line| line.contains("refused by the gpu"));
        told.filter_map(|line| line.split(' ').nth(1).map(String::from))
            .collect()
    }

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn an_image_tries_each_scale_until_one_is_drawn() -> Result<(), String> {
        let mut display = display((64, 48))?;
        display.acquire(16.0);
        let ctx = display.renderer.take().ok_or("device")?.ctx;
        display.renderer = Some(Renderer::new(ctx, NEVER_A_TARGET, &atlas()));
        let mode = display.ready_mode(&empty_scene(), at(Scale::Double));
        let whole = OutputMode::Window {
            samples: 1,
            scale: Scale::Whole,
        };
        assert_eq!((mode, display.output()), (Some(whole), Some(whole)));
        assert_eq!(refused(&mut display), ["200%", "150%"]);
        Ok(())
    }

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn a_card_that_refuses_every_scale_gets_the_menus_alone() -> Result<(), String> {
        let mut display = display((64, 48))?;
        let widest = display.limits().ok_or("device")?.max_texture_size;
        display.resize(Window::Main, widest * 2 + 8, 4);
        display.acquire(16.0);
        assert!(display.has_frame());
        let scene = empty_scene();
        for (chosen, expected) in [
            (Scale::Whole, &["50%"][..]),
            (Scale::Whole, &[]),
            (Scale::Double, &["50%"]),
        ] {
            let mode = display.ready_mode(&scene, at(chosen));
            assert_eq!((mode, display.output()), (Some(OutputMode::Bare), mode));
            assert_eq!(refused(&mut display), expected);
        }
        Ok(())
    }
}
