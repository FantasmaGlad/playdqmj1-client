use playdqmj1_gfx::{GpuContext, IntervalTimer, PassEnds, wgpu};

use crate::software;

fn frame(ctx: &GpuContext, timer: &mut IntervalTimer, view: &wgpu::TextureView, refused: bool) {
    let mut encoder = ctx
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    assert!(timer.begin(7));
    let span = timer.next_span().unwrap_or_default();
    let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations::default(),
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: timer.pass_writes(span, PassEnds::ONLY),
        multiview_mask: None,
    });
    drop(pass);
    if refused {
        encoder.pop_debug_group();
    }
    timer.resolve(&mut encoder);
    ctx.queue.submit([encoder.finish()]);
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn a_refused_frame_never_repeats_the_time_of_the_previous_one() -> Result<(), String> {
    let ctx = software()?;
    let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut timer =
        IntervalTimer::new(&ctx.device, &ctx.queue).ok_or("no timestamps on this adapter")?;
    for refused in [true, false, true, true, false] {
        frame(&ctx, &mut timer, &view, refused);
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| err.to_string())?;
        let mut samples = Vec::new();
        timer.collect(|label, ms| samples.push((label, ms.is_some())));
        assert_eq!(samples, [(7, !refused)]);
    }
    Ok(())
}
