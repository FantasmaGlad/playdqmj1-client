use core::cell::Cell;
use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{GpuContext, PortionedPicture, Scaling, SceneTarget, TargetSpec, wgpu};

use super::{Renderer, WindowFrame};
use crate::diagnostics::cause;
use crate::output::ScenePass;

#[derive(Debug)]
pub(super) struct Target {
    pub(super) scene: SceneTarget,
    picture: Option<(Scaling, PortionedPicture)>,
    slot: usize,
    drawn: Cell<(u32, u32)>,
}

impl Target {
    const fn size(&self) -> (u32, u32) {
        (self.scene.spec.width, self.scene.spec.height)
    }

    pub(super) fn is_direct(&self, pass: &ScenePass) -> bool {
        pass.fills_window && self.size() == pass.drawn
    }

    fn holds(&self, slot: usize, pass: &ScenePass) -> bool {
        let wanted = TargetSpec {
            offscreen: self.scene.spec.offscreen,
            ..pass.target
        };
        let scaling = self.picture.as_ref().map(|(scaling, _)| *scaling);
        self.slot == slot
            && self.scene.spec == wanted
            && (!pass.target.offscreen || scaling == Some(pass.scaling))
    }

    pub(super) fn output<'a>(
        &'a self,
        pass: &ScenePass,
        surface: &'a wgpu::TextureView,
    ) -> &'a wgpu::TextureView {
        let picture = self.scene.picture().filter(|_| !self.is_direct(pass));
        picture.unwrap_or(surface)
    }

    pub(super) fn shown(&self, pass: &ScenePass) -> Option<&wgpu::BindGroup> {
        let picture = self.picture.as_ref().filter(|_| !self.is_direct(pass));
        picture.map(|(_, picture)| picture.group())
    }

    fn show(&self, queue: &wgpu::Queue, pass: &ScenePass) {
        if let Some((_, picture)) = &self.picture
            && self.drawn.replace(pass.drawn) != pass.drawn
        {
            picture.show(queue, self.size(), pass.drawn);
        }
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
            let picture = self.present.bind_portion(device, view, pass.scaling);
            (pass.scaling, picture)
        });
        Target {
            picture,
            scene,
            slot,
            drawn: Cell::default(),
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
        for (slot, pass) in passes.iter().enumerate() {
            let Some(pass) = pass else { continue };
            if let Some(target) = self.targets[window].find(slot, pass) {
                target.show(&self.ctx.queue, pass);
            }
        }
    }

    pub(super) fn show(&self, target: &Target, pass: &ScenePass) {
        target.show(&self.ctx.queue, pass);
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
