mod overlay;
mod timing;

use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{AdapterChoice, ErrorQueue, GpuContext, backend_id, wgpu};

fn finish<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
        std::thread::yield_now();
    }
}

pub fn software() -> Result<GpuContext, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let request = GpuContext::request_adapter(instance, None, AdapterChoice::Software);
    finish(request).map_err(|err| err.to_string())
}

#[test]
fn backends_have_stable_identifiers() {
    let ids = [
        wgpu::Backend::Noop,
        wgpu::Backend::Vulkan,
        wgpu::Backend::Metal,
        wgpu::Backend::Dx12,
        wgpu::Backend::Gl,
        wgpu::Backend::BrowserWebGpu,
    ]
    .map(backend_id);
    assert_eq!(ids, ["noop", "vulkan", "metal", "dx12", "gles", "webgpu"]);
}

#[test]
fn error_queue_is_bounded_and_counts_what_it_does_not_keep() {
    let queue = ErrorQueue::default();
    for _ in 0..3 {
        queue.push(String::from("same"));
    }
    for index in 0..20 {
        queue.push(format!("error {index}"));
    }
    let mut lines = Vec::new();
    queue.drain(&mut lines);
    assert_eq!(lines.len(), 18);
    assert_eq!(lines[0], "same");
    assert_eq!(lines[16], "2 more gpu errors repeated");
    assert_eq!(lines[17], "5 more gpu errors not kept");
    lines.clear();
    queue.drain(&mut lines);
    assert_eq!(lines, Vec::<String>::new());
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn an_uncaptured_gpu_error_is_queued_and_the_process_continues() -> Result<(), String> {
    let ctx = software()?;
    let _ = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("invalid"),
        size: 16,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::VERTEX,
        mapped_at_creation: false,
    });
    let mut lines = Vec::new();
    ctx.errors.drain(&mut lines);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("gpu error: "), "{lines:?}");
    assert!(!ctx.is_lost());
    Ok(())
}
