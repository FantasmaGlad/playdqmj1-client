use playdqmj1_gfx::{
    Camera, DrawStats, FilterMode, GpuDraw, GpuModel, IntervalTimer, OverlayLayer, PassEnds,
    SceneUniforms, wgpu,
};

use super::targets::Target;
use super::{FrameStats, Renderer, VIEWS_PER_WINDOW, WindowFrame};
use crate::layout::ViewportRect;
use crate::output::{DrawnPicture, ScenePass, ScreenView};
use crate::scene::{Scene, SceneParams};

#[derive(Debug)]
pub(super) struct Picture<'a> {
    pub(super) frame: &'a WindowFrame<'a>,
    pub(super) passes: &'a [Option<ScenePass>; 2],
    pub(super) targets: [Option<&'a Target>; 2],
    pub(super) overlay: Option<&'a OverlayLayer>,
    pub(super) timer: Option<(&'a IntervalTimer, usize)>,
}

impl Picture<'_> {
    fn pass_writes(&self, ends: PassEnds) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let (timer, span) = self.timer?;
        timer.pass_writes(span, ends)
    }
}

impl Renderer {
    pub(super) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface: &wgpu::TextureView,
        picture: &Picture<'_>,
    ) -> FrameStats {
        let frame = picture.frame;
        let drawn = || {
            let pairs = picture.passes.iter().zip(picture.targets);
            pairs.filter_map(|(pass, target)| Some((pass.as_ref()?, target?)))
        };
        let direct = drawn().any(|(pass, _)| !pass.target.offscreen);
        let finish = !direct || (picture.overlay.is_some() && !frame.overlay.is_empty());
        let last = drawn().count();
        let mut stats = FrameStats {
            scene: None,
            overlay_triangles: Some(0),
            picture: DrawnPicture::of(picture.passes),
        };
        for (index, (pass, target)) in drawn().enumerate() {
            let ends = PassEnds {
                first: index == 0,
                last: !finish && index + 1 == last,
            };
            let writes = picture.pass_writes(ends);
            self.draw_scene(encoder, surface, (pass, target), frame, writes, &mut stats);
        }
        if finish {
            let ends = PassEnds {
                first: last == 0,
                last: true,
            };
            let writes = picture.pass_writes(ends);
            let mut pass = finish_pass(encoder, surface, direct, writes);
            for (scene, target) in drawn() {
                if let Some(group) = target.shown() {
                    set_viewport(&mut pass, scene.place);
                    self.present.draw(&mut pass, group);
                }
            }
            set_viewport(&mut pass, ViewportRect::full(frame.size.0, frame.size.1));
            if let Some(layer) = picture.overlay {
                stats.overlay_triangles = Some(layer.draw(&mut pass, &self.overlay));
            }
        }
        stats
    }

    fn draw_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface: &wgpu::TextureView,
        (scene_pass, target): (&ScenePass, &Target),
        frame: &WindowFrame<'_>,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
        stats: &mut FrameStats,
    ) {
        let [r, g, b] = frame.scene.params.clear;
        let (view, resolve_target) = target
            .scene
            .attachments(target.scene.picture().unwrap_or(surface));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ds_scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                    store: if resolve_target.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target.scene.depth(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            occlusion_query_set: None,
            timestamp_writes,
            multiview_mask: None,
        });
        let first_slot = frame.window.index() * VIEWS_PER_WINDOW;
        for view in scene_pass.views.iter().flatten() {
            let drawing = (scene_pass.target.samples, frame.filter);
            self.draw_screen(&mut pass, first_slot, view, frame.scene, drawing, stats);
        }
        let spec = target.scene.spec;
        set_viewport(&mut pass, ViewportRect::full(spec.width, spec.height));
    }

    fn draw_screen(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        first_slot: usize,
        view: &ScreenView,
        scene: &Scene,
        drawing: (u32, FilterMode),
        stats: &mut FrameStats,
    ) {
        let uniforms = view_uniforms(&view.camera, view.rect, &scene.params);
        let slot = first_slot + view.index;
        let Some(group) = self.pipeline.write_view(&self.ctx.queue, slot, &uniforms) else {
            return;
        };
        set_viewport(pass, view.rect);
        pass.set_bind_group(0, group, &[]);
        self.draw_instances(pass, scene, drawing, &mut stats.scene);
    }

    fn draw_instances(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        scene: &Scene,
        drawing: (u32, FilterMode),
        stats: &mut Option<DrawStats>,
    ) {
        let models = || {
            let instances = scene.instances.iter().enumerate();
            instances
                .filter_map(|(index, instance)| Some((index, self.models.get(instance.model)?)))
        };
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, (index, model), &model.opaque, drawing, stats);
        }
        for (index, model) in models() {
            let stats = stats.get_or_insert_default();
            self.draw_model(pass, (index, model), &model.translucent, drawing, stats);
        }
    }

    fn draw_model(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        (instance, model): (usize, &GpuModel),
        draws: &[GpuDraw],
        (samples, filter): (u32, FilterMode),
        stats: &mut DrawStats,
    ) {
        if draws.is_empty() {
            return;
        }
        model.bind_geometry(pass);
        self.palettes.bind(pass, 2, instance);
        let (mut bound_key, mut bound_material) = (None, None);
        for draw in draws {
            if bound_key != Some(draw.key) {
                let Some(pipeline) = self.pipeline.pipeline(draw.key, samples) else {
                    continue;
                };
                pass.set_pipeline(pipeline);
                bound_key = Some(draw.key);
            }
            if bound_material != Some(draw.material) {
                let Some(material) = model.material_group(draw.material, filter) else {
                    continue;
                };
                pass.set_bind_group(1, material, &[]);
                bound_material = Some(draw.material);
            }
            pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            stats.draw_calls += 1;
            stats.triangles += (draw.indices.end - draw.indices.start) / 3;
        }
    }
}

fn finish_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    surface: &wgpu::TextureView,
    keep: bool,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("present"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: surface,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: if keep {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                },
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes,
        multiview_mask: None,
    })
}

fn set_viewport(pass: &mut wgpu::RenderPass<'_>, rect: ViewportRect) {
    pass.set_viewport(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
        0.0,
        1.0,
    );
    pass.set_scissor_rect(rect.x, rect.y, rect.width, rect.height);
}

fn view_uniforms(camera: &Camera, rect: ViewportRect, params: &SceneParams) -> SceneUniforms {
    let view_projection = camera.view_projection(rect.width, rect.height);
    let toward_viewer = (camera.eye - camera.target).normalize();
    let directions = params.lights.map(|light| light.toward.normalize());
    let extend = |[x, y, z]: [f32; 3]| [x, y, z, 0.0];
    SceneUniforms {
        view_projection: view_projection.to_cols_array_2d(),
        fog_color: params.fog.map_or([0.0; 4], |fog| extend(fog.color)),
        fog_params: params
            .fog
            .map_or([0.0; 4], |fog| [fog.start, fog.end, 1.0, 0.0]),
        light_direction: directions.map(|toward| extend(toward.to_array())),
        light_half: directions.map(|toward| extend((toward + toward_viewer).scale(0.5).to_array())),
        light_color: params.lights.map(|light| extend(light.color)),
    }
}
