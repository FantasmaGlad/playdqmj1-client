use std::path::Path;

use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::Nsbtx;
use playdqmj1_core::nds::Rom;
use playdqmj1_core::nds::fpk::FpkArchive;
use playdqmj1_render::{
    AnimClock, BonePose, Camera, FramePacing, Mat4, Quat, Vec3, decode_gx_commands,
    decode_model_mesh, decode_texture,
};

#[test]
fn math_vectors_quats_and_matrices_stay_finite() {
    let a = Vec3::new(1.0, 2.0, 3.0);
    let b = Vec3::new(4.0, 5.0, 6.0);
    let mid = a.lerp(b, 0.5);
    assert!((mid.x - 2.5).abs() < 1e-5);
    assert!((mid.y - 3.5).abs() < 1e-5);
    assert!((mid.z - 4.5).abs() < 1e-5);

    let q0 = Quat::IDENTITY;
    let q1 = Quat {
        x: 0.0,
        y: core::f32::consts::FRAC_1_SQRT_2,
        z: 0.0,
        w: core::f32::consts::FRAC_1_SQRT_2,
    };
    let half = q0.slerp(q1, 0.5);
    let norm = (half.x * half.x + half.y * half.y + half.z * half.z + half.w * half.w).sqrt();
    assert!((norm - 1.0).abs() < 1e-5);

    let cam = Camera::default_viewer();
    let vp = cam.view_projection(1280, 720);
    for col in vp.to_cols_array_2d() {
        for v in col {
            assert!(v.is_finite());
        }
    }
    let id_mul = Mat4::IDENTITY * vp;
    assert_eq!(id_mul, vp);
}

#[test]
fn anim_clock_distinguishes_smooth_and_classic_ds_pacing() {
    let mut smooth = AnimClock::new(10, FramePacing::SmoothInterpolated);
    smooth.advance(1.0 / 240.0);
    let (f0, f1, alpha) = smooth.sample_indices();
    assert_eq!(f0, 0);
    assert_eq!(f1, 1);
    assert!(alpha > 0.1 && alpha < 0.2);

    let mut classic = AnimClock::new(10, FramePacing::ClassicDs30Fps);
    classic.advance(1.0 / 240.0);
    let (cf0, cf1, calpha) = classic.sample_indices();
    assert_eq!(cf0, 0);
    assert_eq!(cf1, 1);
    assert!(calpha.abs() < 1e-6);

    let pose_a = BonePose::IDENTITY;
    let pose_b = BonePose {
        translation: Vec3::new(2.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };
    let interp = pose_a.interpolate(pose_b, 0.25);
    assert!((interp.translation.x - 0.5).abs() < 1e-5);
}

#[test]
fn gx_command_decoder_triangulates_triangles_and_quads() {
    let mut stream = Vec::new();
    stream.extend_from_slice(&[0x40, 0x23, 0x23, 0x23]);
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&0x0000_1000u32.to_le_bytes());
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&0x1000_0000u32.to_le_bytes());
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&[0x41, 0x40, 0x24, 0x24]);
    stream.extend_from_slice(&1u32.to_le_bytes());
    stream.extend_from_slice(&0u32.to_le_bytes());
    stream.extend_from_slice(&0x0000_0040u32.to_le_bytes());
    stream.extend_from_slice(&[0x24, 0x24, 0x41, 0x00]);
    stream.extend_from_slice(&0x0001_0040u32.to_le_bytes());
    stream.extend_from_slice(&0x0001_0000u32.to_le_bytes());

    let mesh = decode_gx_commands(&stream, 1.0);
    assert_eq!(mesh.vertices.len(), 7);
    assert_eq!(mesh.indices.len(), 9);
}

#[test]
fn real_eur_rom_decodes_nsbmd_mesh_and_nsbtx_texture() -> Result<(), String> {
    let rom_path = Path::new("../../../roms/eur/dqmj1-eur.nds");
    if !rom_path.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(rom_path).map_err(|e| format!("{e}"))?;
    let rom = Rom::parse(&bytes).map_err(|e| format!("{e}"))?;

    let mut decoded_models = 0usize;
    let mut decoded_textures = 0usize;

    for entry in rom.nitrofs().entries() {
        let Ok(data) = rom.nitrofs().file_by_id(usize::from(entry.file_id)) else {
            continue;
        };
        if data.starts_with(b"BMD0") && decoded_models < 4 {
            if let Ok(bmd) = Nsbmd::parse(data)
                && let Some(model) = bmd.models().first()
            {
                let mesh = decode_model_mesh(model);
                if !mesh.indices.is_empty() {
                    decoded_models += 1;
                }
            }
        } else if data.starts_with(b"BTX0") && decoded_textures < 4 {
            if let Ok(btx) = Nsbtx::parse(data) {
                let tex0 = &btx.tex0;
                if let Some(tex) = tex0.textures().first()
                    && let Some(img) = decode_texture(tex0, tex, tex0.palettes().first())
                {
                    assert_eq!(img.rgba.len(), (img.width * img.height * 4) as usize);
                    decoded_textures += 1;
                }
            }
        } else if data.starts_with(b"FPK\0")
            && (decoded_models < 4 || decoded_textures < 4)
            && let Ok(fpk) = FpkArchive::parse(data)
        {
            for item in fpk.entries() {
                if item.data.starts_with(b"BMD0") && decoded_models < 4 {
                    if let Ok(bmd) = Nsbmd::parse(item.data)
                        && let Some(model) = bmd.models().first()
                    {
                        let mesh = decode_model_mesh(model);
                        if !mesh.indices.is_empty() {
                            decoded_models += 1;
                        }
                    }
                } else if item.data.starts_with(b"BTX0")
                    && decoded_textures < 4
                    && let Ok(btx) = Nsbtx::parse(item.data)
                {
                    let tex0 = &btx.tex0;
                    if let Some(tex) = tex0.textures().first()
                        && let Some(img) = decode_texture(tex0, tex, tex0.palettes().first())
                    {
                        assert_eq!(img.rgba.len(), (img.width * img.height * 4) as usize);
                        decoded_textures += 1;
                    }
                }
            }
        }
        if decoded_models >= 4 && decoded_textures >= 4 {
            break;
        }
    }

    assert!(decoded_models > 0);
    assert!(decoded_textures > 0);
    Ok(())
}

#[test]
fn timestamp_delta_uses_the_queue_period_and_rejects_reversed_ticks() {
    assert_eq!(
        playdqmj1_render::timestamp_delta_ms(1_000, 2_501_000, 1.0),
        Some(2.5)
    );
    assert_eq!(
        playdqmj1_render::timestamp_delta_ms(0, 100_000, 83.333),
        Some(8.3333)
    );
    assert_eq!(playdqmj1_render::timestamp_delta_ms(10, 5, 1.0), None);
    assert_eq!(playdqmj1_render::timestamp_delta_ms(0, 5, 0.0), None);
    assert_eq!(playdqmj1_render::timestamp_delta_ms(0, 5, f32::NAN), None);
}

#[test]
fn accounted_texel_sizes_match_the_wgpu_format_table() {
    assert_eq!(
        playdqmj1_render::COLOR_TEXTURE_FORMAT.block_copy_size(None),
        u32::try_from(playdqmj1_render::COLOR_TEXEL_BYTES).ok()
    );
    assert_eq!(
        playdqmj1_render::DEPTH_FORMAT.block_copy_size(None),
        u32::try_from(playdqmj1_render::DEPTH_TEXEL_BYTES).ok()
    );
}
