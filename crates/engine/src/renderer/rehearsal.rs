use playdqmj1_gfx::{COLOR_TEXEL_BYTES, IntervalTimer, SceneTarget, wgpu};

use super::passes::Picture;
use super::{Renderer, Target, WindowFrame};
use crate::diagnostics::{Reading, cause, measured_ms};
use crate::output::{ScenePass, scene_passes};
use crate::stopwatch::Stopwatch;

#[derive(Debug)]
struct Output {
    size: (u32, u32),
    view: wgpu::TextureView,
}

#[derive(Debug)]
pub(super) struct Rehearsal {
    timer: Option<IntervalTimer>,
    outputs: Vec<Output>,
    targets: Vec<(usize, Target)>,
}

impl Rehearsal {
    pub(super) fn textures(&self) -> u32 {
        let targets = self.targets.iter();
        self.outputs.len() as u32
            + targets
                .map(|(_, target)| target.scene.texture_count())
                .sum::<u32>()
    }

    pub(super) fn bytes(&self) -> u64 {
        let texels = |output: &Output| u64::from(output.size.0) * u64::from(output.size.1);
        let outputs: u64 = self.outputs.iter().map(texels).sum();
        let targets: u64 = self.targets.iter().map(|(_, t)| t.scene.bytes()).sum();
        let timer = self.timer.as_ref();
        outputs * COLOR_TEXEL_BYTES + targets + timer.map_or(0, IntervalTimer::allocated_bytes)
    }

    fn target(&self, slot: usize, pass: &ScenePass) -> Option<&Target> {
        let targets = self.targets.iter().filter(|(index, _)| *index == slot);
        targets.map(|(_, target)| target).find(|t| t.fits(pass))
    }
}

impl Renderer {
    pub fn collect_rehearsals(&mut self, mut each: impl FnMut(u64, Reading)) {
        let rehearsal = self.rehearsal.as_mut();
        if let Some(timer) = rehearsal.and_then(|rehearsal| rehearsal.timer.as_mut()) {
            timer.collect(|label, ms| each(label, ms.ok_or(cause::FAILED)));
        }
    }

    pub fn end_rehearsals(&mut self) {
        if self.rehearsal.take().is_some() {
            self.models.return_filters();
        }
    }

    pub fn rehearse(
        &mut self,
        frames: &[WindowFrame<'_>],
        label: u64,
        stopwatch: Option<&Stopwatch>,
    ) -> Option<Reading> {
        if frames.is_empty() {
            return None;
        }
        let (device, queue) = (&self.ctx.device, &self.ctx.queue);
        let rehearsal = self.rehearsal.get_or_insert_with(|| Rehearsal {
            timer: IntervalTimer::new(device, queue),
            outputs: Vec::new(),
            targets: Vec::new(),
        });
        for frame in frames {
            let ids = frame.scene.instances.iter().map(|instance| instance.model);
            let ready = self
                .models
                .borrow_filter(&self.ctx, &mut self.pipeline, ids, frame.filter);
            if !ready {
                return None;
            }
        }
        if let Some(timer) = rehearsal.timer.as_mut()
            && !timer.begin(label)
        {
            return None;
        }
        for frame in frames {
            self.prepare_rehearsal(frame);
        }
        let start = stopwatch.map(Stopwatch::now_ms);
        self.draw_rehearsal(frames);
        let elapsed = stopwatch.zip(start);
        Some(
            elapsed
                .ok_or(cause::NOT_REPORTED)
                .and_then(|(stopwatch, start)| measured_ms((stopwatch.now_ms() - start) as f32)),
        )
    }

    fn prepare_rehearsal(&mut self, frame: &WindowFrame<'_>) {
        let passes = scene_passes(frame.mode, frame.size, frame.layout, frame.scene.cameras);
        for (slot, pass) in passes.iter().enumerate() {
            let Some(pass) = pass else { continue };
            if self.rehearsal_target(slot, pass).is_none() {
                let target = self.create_target(pass);
                if let Some(rehearsal) = self.rehearsal.as_mut() {
                    rehearsal.targets.push((slot, target));
                }
            }
        }
        let Some(rehearsal) = self.rehearsal.as_mut() else {
            return;
        };
        if rehearsal.outputs.iter().all(|o| o.size != frame.size) {
            rehearsal.outputs.push(Output {
                size: frame.size,
                view: SceneTarget::output(&self.ctx.device, self.pipeline.format, frame.size),
            });
        }
    }

    fn rehearsal_target(&self, slot: usize, pass: &ScenePass) -> Option<&Target> {
        let shown = self
            .targets
            .iter()
            .filter_map(|window| window[slot].as_ref());
        shown.into_iter().find(|t| t.fits(pass)).or_else(|| {
            let rehearsal = self.rehearsal.as_ref()?;
            rehearsal.target(slot, pass)
        })
    }

    fn draw_rehearsal(&mut self, frames: &[WindowFrame<'_>]) {
        let descriptor = wgpu::CommandEncoderDescriptor {
            label: Some("ds_rehearsal"),
        };
        let mut encoder = self.ctx.device.create_command_encoder(&descriptor);
        for frame in frames {
            let timer = self.rehearsal.as_mut().and_then(|r| r.timer.as_mut());
            let span = timer.and_then(IntervalTimer::next_span);
            let Some(rehearsal) = self.rehearsal.as_ref() else {
                return;
            };
            let output = rehearsal.outputs.iter().find(|o| o.size == frame.size);
            let Some(output) = output else { continue };
            let passes = scene_passes(frame.mode, frame.size, frame.layout, frame.scene.cameras);
            let target = |slot: usize| self.rehearsal_target(slot, passes[slot].as_ref()?);
            let picture = Picture {
                frame,
                passes: &passes,
                targets: [target(0), target(1)],
                overlay: None,
                timer: rehearsal.timer.as_ref().zip(span),
            };
            self.encode(&mut encoder, &output.view, &picture);
        }
        let timer = self.rehearsal.as_mut().and_then(|r| r.timer.as_mut());
        if let Some(timer) = timer {
            timer.resolve(&mut encoder);
        }
        self.ctx.queue.submit([encoder.finish()]);
    }
}
