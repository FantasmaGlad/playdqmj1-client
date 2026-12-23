use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{GpuContext, Scaling, SceneTarget, TargetSpec, wgpu};

use super::{Renderer, WindowFrame};
use crate::diagnostics::cause;
use crate::layout::Window;
use crate::output::{OutputMode, ScenePass, scene_passes};

#[derive(Debug)]
pub(super) struct Target {
    pub(super) scene: SceneTarget,
    picture: Option<(Scaling, wgpu::BindGroup)>,
    slot: usize,
}

impl Target {
    fn holds(&self, slot: usize, pass: &ScenePass) -> bool {
        let scaling = self.picture.as_ref().map(|(scaling, _)| *scaling);
        self.slot == slot
            && self.scene.spec == pass.target
            && (!pass.target.offscreen || scaling == Some(pass.scaling))
    }

    pub(super) fn shown(&self) -> Option<&wgpu::BindGroup> {
        self.picture.as_ref().map(|(_, group)| group)
    }
}

#[derive(Debug, Default)]
pub(super) struct Targets(Vec<Target>);

impl Targets {
    pub(super) fn find(&self, slot: usize, pass: &ScenePass) -> Option<&Target> {
        self.0.iter().find(|target| target.holds(slot, pass))
    }

    pub(super) fn push(&mut self, target: Target) {
        self.0.push(target);
    }

    fn remove(&mut self, slot: usize, spec: TargetSpec) {
        self.0
            .retain(|target| target.slot != slot || target.scene.spec != spec);
    }

    fn retain_for(&mut self, passes: &[Option<ScenePass>; 2]) {
        self.0.retain(|target| {
            let pass = passes.get(target.slot).and_then(Option::as_ref);
            pass.is_some_and(|pass| target.holds(target.slot, pass))
        });
    }

    pub(super) fn textures(&self) -> u32 {
        self.0.iter().map(|t| t.scene.texture_count()).sum()
    }

    pub(super) fn bytes(&self) -> u64 {
        self.0.iter().map(|t| t.scene.bytes()).sum()
    }
}

type Answer = Pin<Box<dyn Future<Output = Option<wgpu::Error>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    pub window: Window,
    pub size: (u32, u32),
    pub mode: OutputMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub asked: Asked,
    pub cause: &'static str,
}

pub(super) struct Creation {
    asked: Asked,
    slot: usize,
    spec: TargetSpec,
    answer: Answer,
}

impl fmt::Debug for Creation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Creation")
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}

impl Creation {
    fn watch<T>(ctx: &GpuContext, create: impl FnOnce() -> T) -> (T, Answer) {
        let memory = ctx.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = ctx.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let created = create();
        let (validation, memory) = (validation.pop(), memory.pop());
        let answer = Box::pin(async move {
            match validation.await {
                Some(error) => Some(error),
                None => memory.await,
            }
        });
        (created, answer)
    }
}

impl Renderer {
    pub(super) fn create_target(&mut self, slot: usize, pass: &ScenePass) -> Target {
        self.pipeline.prepare(&self.ctx.device, pass.target.samples);
        self.new_target(slot, pass)
    }

    fn new_target(&self, slot: usize, pass: &ScenePass) -> Target {
        let device = &self.ctx.device;
        let scene = SceneTarget::new(device, self.pipeline.format, pass.target);
        let picture = scene.picture().map(|view| {
            let group = self.present.bind(device, view, pass.scaling);
            (pass.scaling, group)
        });
        Target {
            scene,
            picture,
            slot,
        }
    }

    pub fn prepare_targets(&mut self, frame: &WindowFrame<'_>) {
        let passes = scene_passes(frame.mode, frame.size, frame.layout, frame.scene.cameras);
        self.keep_targets(frame, &passes);
    }

    pub(super) fn keep_targets(
        &mut self,
        frame: &WindowFrame<'_>,
        passes: &[Option<ScenePass>; 2],
    ) {
        let window = frame.window.index();
        self.targets[window].retain_for(passes);
        for (slot, pass) in passes.iter().enumerate() {
            let Some(pass) = pass else { continue };
            if self.targets[window].find(slot, pass).is_none() {
                self.pipeline.prepare(&self.ctx.device, pass.target.samples);
                let (target, answer) = Creation::watch(&self.ctx, || self.new_target(slot, pass));
                self.targets[window].push(target);
                self.creations.push(Creation {
                    asked: Asked {
                        window: frame.window,
                        size: frame.size,
                        mode: frame.mode,
                    },
                    slot,
                    spec: pass.target,
                    answer,
                });
            }
        }
        self.settle_creations();
    }

    pub fn settle_creations(&mut self) {
        let mut context = Context::from_waker(Waker::noop());
        let (targets, refused, errors) = (&mut self.targets, &mut self.refused, &self.ctx.errors);
        self.creations.retain_mut(|creation| {
            let Poll::Ready(error) = creation.answer.as_mut().poll(&mut context) else {
                return true;
            };
            if let Some(error) = error {
                let asked = creation.asked;
                targets[asked.window.index()].remove(creation.slot, creation.spec);
                let cause = match error {
                    wgpu::Error::OutOfMemory { .. } => cause::OUT_OF_MEMORY,
                    _ => cause::REFUSED,
                };
                refused.push(Refusal { asked, cause });
                errors.push(format!("gpu error: {error}"));
            }
            false
        });
    }

    pub const fn is_creating(&self) -> bool {
        !self.creations.is_empty()
    }

    pub fn take_refusals(&mut self) -> Vec<Refusal> {
        core::mem::take(&mut self.refused)
    }
}

#[cfg(test)]
mod tests {
    use playdqmj1_gfx::AdapterChoice;

    use super::*;
    use crate::display::software::{atlas, finished};
    use crate::resolution::Scale;

    #[test]
    #[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
    fn a_late_refusal_leaves_the_target_drawn_since() -> Result<(), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let request = GpuContext::request_adapter(instance, None, AdapterChoice::Software);
        let ctx = finished(request).map_err(|err| err.to_string())?;
        let mut renderer = Renderer::new(ctx, wgpu::TextureFormat::Rgba8Unorm, &atlas());
        let spec = |width| TargetSpec {
            width,
            height: 24,
            samples: 1,
            offscreen: true,
        };
        let device = &renderer.ctx.device;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        for width in [32, 128] {
            let target = Target {
                scene: SceneTarget::new(device, format, spec(width)),
                picture: None,
                slot: 0,
            };
            renderer.targets[0].push(target);
        }
        let asked = Asked {
            window: Window::Main,
            size: (64, 48),
            mode: OutputMode::Window {
                samples: 1,
                scale: Scale::Double,
            },
        };
        let error = wgpu::Error::OutOfMemory {
            source: "the test".into(),
        };
        renderer.creations.push(Creation {
            asked,
            slot: 0,
            spec: spec(128),
            answer: Box::pin(core::future::ready(Some(error))),
        });
        renderer.settle_creations();
        let kept = renderer.targets[0].0.iter().map(|t| t.scene.spec);
        assert_eq!(kept.collect::<Vec<_>>(), [spec(32)]);
        let cause = cause::OUT_OF_MEMORY;
        assert_eq!(renderer.take_refusals(), [Refusal { asked, cause }]);
        Ok(())
    }
}
