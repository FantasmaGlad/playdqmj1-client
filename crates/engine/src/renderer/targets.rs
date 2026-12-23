use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{GpuContext, Scaling, SceneTarget, wgpu};

use super::{Renderer, WindowFrame};
use crate::diagnostics::cause;
use crate::output::ScenePass;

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

pub(super) struct Creation {
    window: usize,
    answer: Answer,
}

impl fmt::Debug for Creation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Creation")
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

impl Creation {
    fn watch<T>(ctx: &GpuContext, window: usize, create: impl FnOnce() -> T) -> (T, Self) {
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
        (created, Self { window, answer })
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
                let (target, creation) =
                    Creation::watch(&self.ctx, window, || self.new_target(slot, pass));
                self.targets[window].push(target);
                self.creations.push(creation);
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
                targets[creation.window] = Targets::default();
                *refused = Some(match error {
                    wgpu::Error::OutOfMemory { .. } => cause::OUT_OF_MEMORY,
                    _ => cause::REFUSED,
                });
                errors.push(format!("gpu error: {error}"));
            }
            false
        });
    }

    pub const fn is_creating(&self) -> bool {
        !self.creations.is_empty()
    }

    pub const fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }
}
