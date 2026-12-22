use playdqmj1_gfx::{Scaling, SceneTarget, wgpu};

use super::{Renderer, WindowFrame};
use crate::output::{OutputMode, ScenePass};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Purpose {
    size: (u32, u32),
    mode: OutputMode,
}

impl Purpose {
    const fn of(frame: &WindowFrame<'_>) -> Self {
        Self {
            size: frame.size,
            mode: frame.mode,
        }
    }

    fn differs_by_scale(self, other: Self) -> bool {
        match (self.mode, other.mode) {
            (
                OutputMode::Window { samples, .. },
                OutputMode::Window {
                    samples: others, ..
                },
            ) => samples == others && self.size == other.size,
            _ => false,
        }
    }
}

#[derive(Debug)]
pub(super) struct Target {
    pub(super) scene: SceneTarget,
    pub(super) picture: Option<(Scaling, wgpu::BindGroup)>,
    slot: usize,
    purpose: Purpose,
}

impl Target {
    fn fits(&self, slot: usize, pass: &ScenePass) -> bool {
        let scaling = self.picture.as_ref().map(|(scaling, _)| *scaling);
        self.slot == slot
            && self.scene.spec == pass.spec
            && scaling == pass.place.map(|(_, scaling)| scaling)
    }
}

#[derive(Debug, Default)]
pub(super) struct Targets(Vec<Target>);

impl Targets {
    pub(super) fn find(&self, slot: usize, pass: &ScenePass) -> Option<&Target> {
        self.0.iter().find(|target| target.fits(slot, pass))
    }

    pub(super) fn push(&mut self, target: Target) {
        self.0.push(target);
    }

    pub(super) fn retain_for(&mut self, frame: &WindowFrame<'_>, passes: &[Option<ScenePass>; 2]) {
        let purpose = Purpose::of(frame);
        self.0.retain(|target| {
            let pass = passes.get(target.slot).and_then(Option::as_ref);
            pass.is_some_and(|pass| {
                target.fits(target.slot, pass) || target.purpose.differs_by_scale(purpose)
            })
        });
    }

    pub(super) fn textures(&self) -> u32 {
        self.0.iter().map(|t| t.scene.texture_count()).sum()
    }

    pub(super) fn bytes(&self) -> u64 {
        self.0.iter().map(|t| t.scene.bytes()).sum()
    }
}

impl Renderer {
    pub(super) fn create_target(
        &mut self,
        frame: &WindowFrame<'_>,
        slot: usize,
        pass: &ScenePass,
    ) -> Target {
        let device = &self.ctx.device;
        self.pipeline.prepare(device, pass.spec.samples);
        let scene = SceneTarget::new(device, self.pipeline.format, pass.spec);
        let picture = scene.picture().zip(pass.place);
        Target {
            picture: picture.map(|(view, (_, scaling))| {
                let group = self.present.bind(device, view, scaling);
                (scaling, group)
            }),
            scene,
            slot,
            purpose: Purpose::of(frame),
        }
    }

    pub(super) fn keep_targets(
        &mut self,
        frame: &WindowFrame<'_>,
        passes: &[Option<ScenePass>; 2],
    ) {
        let window = frame.window.index();
        self.targets[window].retain_for(frame, passes);
        for (slot, pass) in passes.iter().enumerate() {
            let Some(pass) = pass else { continue };
            if self.targets[window].find(slot, pass).is_none() {
                let target = self.create_target(frame, slot, pass);
                self.targets[window].push(target);
            }
        }
    }
}
