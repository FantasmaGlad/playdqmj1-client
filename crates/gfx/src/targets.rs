use crate::pipeline::{COLOR_TEXEL_BYTES, DEPTH_FORMAT, DEPTH_TEXEL_BYTES};

pub const MSAA_SAMPLES: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetSpec {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub offscreen: bool,
}

#[derive(Debug)]
pub struct SceneTarget {
    pub spec: TargetSpec,
    multisampled: Option<wgpu::TextureView>,
    picture: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

fn attachment(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    spec: TargetSpec,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: spec.width,
            height: spec.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: spec.samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl SceneTarget {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, spec: TargetSpec) -> Self {
        let none = wgpu::TextureUsages::empty();
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING;
        let single = TargetSpec { samples: 1, ..spec };
        Self {
            spec,
            multisampled: (spec.samples > 1)
                .then(|| attachment(device, "scene_multisampled", format, spec, none)),
            picture: spec
                .offscreen
                .then(|| attachment(device, "scene_picture", format, single, sampled)),
            depth: attachment(device, "scene_depth", DEPTH_FORMAT, spec, none),
        }
    }

    pub fn output(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        (width, height): (u32, u32),
    ) -> wgpu::TextureView {
        let spec = TargetSpec {
            width,
            height,
            samples: 1,
            offscreen: true,
        };
        let none = wgpu::TextureUsages::empty();
        attachment(device, "scene_output", format, spec, none)
    }

    pub const fn picture(&self) -> Option<&wgpu::TextureView> {
        self.picture.as_ref()
    }

    pub fn texture_count(&self) -> u32 {
        1 + u32::from(self.multisampled.is_some()) + u32::from(self.picture.is_some())
    }

    pub fn bytes(&self) -> u64 {
        let texels = u64::from(self.spec.width) * u64::from(self.spec.height);
        let samples = u64::from(self.spec.samples);
        let color = if self.multisampled.is_some() {
            samples
        } else {
            0
        };
        let picture = u64::from(self.picture.is_some());
        texels * ((color + picture) * COLOR_TEXEL_BYTES + samples * DEPTH_TEXEL_BYTES)
    }

    pub fn attachments<'a>(
        &'a self,
        surface: &'a wgpu::TextureView,
    ) -> (&'a wgpu::TextureView, Option<&'a wgpu::TextureView>) {
        let output = self.picture.as_ref().unwrap_or(surface);
        match self.multisampled.as_ref() {
            Some(multisampled) => (multisampled, Some(output)),
            None => (output, None),
        }
    }

    pub const fn depth(&self) -> &wgpu::TextureView {
        &self.depth
    }
}

pub fn supports_multisampling(adapter: &wgpu::Adapter, format: wgpu::TextureFormat) -> bool {
    let flags = |format| adapter.get_texture_format_features(format).flags;
    [format, DEPTH_FORMAT]
        .into_iter()
        .all(|format| flags(format).sample_count_supported(MSAA_SAMPLES))
        && flags(format).contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
}
