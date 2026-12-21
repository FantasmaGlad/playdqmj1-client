use std::path::Path;

use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::Nsbtx;
use playdqmj1_core::nds::Rom;
use playdqmj1_core::nds::fpk::FpkArchive;
use playdqmj1_gfx::{
    AnimClock, BonePose, Camera, FramePacing, IndexData, Mat4, MaterialTextures, Quat, Vec3,
    build_model_mesh, decode_material_textures,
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
fn weighted_matrices_blend_translations_and_keep_an_affine_row() {
    let a = Mat4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [2.0, 0.0, 0.0, 1.0],
    ]);
    let blended = Mat4::weighted_sum([(a, 0.25), (Mat4::IDENTITY, 0.75)]);
    assert_eq!(blended.transform_point([0.0, 0.0, 0.0]), [0.5, 0.0, 0.0]);
    assert_eq!(blended.0[3][3], 1.0);
    assert_eq!(blended.transform_vector([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    let scaled = Mat4::uniform_scale(2.0) * a;
    assert_eq!(scaled.transform_point([1.0, 1.0, 1.0]), [6.0, 2.0, 2.0]);
}

fn rom_blobs(rom: &Rom<'_>) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in rom.nitrofs().entries() {
        let Some(Ok(data)) = rom.nitrofs().file_by_path(&entry.path) else {
            continue;
        };
        if data.starts_with(b"FPK\0")
            && let Ok(fpk) = FpkArchive::parse(data)
        {
            for item in fpk.entries() {
                out.push((format!("{}/{}", entry.path, item.name), item.data.to_vec()));
            }
        } else {
            out.push((entry.path.clone(), data.to_vec()));
        }
    }
    out
}

fn textured_count(textures: &MaterialTextures) -> u32 {
    textures
        .images
        .iter()
        .filter(|image| image.is_some())
        .count() as u32
}

#[test]
fn real_eur_rom_models_execute_their_render_commands() -> Result<(), String> {
    let rom_path = Path::new("../../../roms/eur/dqmj1-eur.nds");
    if !rom_path.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(rom_path).map_err(|e| format!("{e}"))?;
    let rom = Rom::parse(&bytes).map_err(|e| format!("{e}"))?;
    let blobs = rom_blobs(&rom);
    let external: Vec<Nsbtx<'_>> = blobs
        .iter()
        .filter(|(_, data)| data.starts_with(b"BTX0"))
        .filter_map(|(_, data)| Nsbtx::parse(data).ok())
        .collect();
    let mut models = 0usize;
    let mut textured = [0u32; 3];
    let mut wide_indices = 0usize;
    let mut ignored = 0u32;
    for (path, data) in &blobs {
        if !data.starts_with(b"BMD0") {
            continue;
        }
        let bmd = Nsbmd::parse(data).map_err(|e| format!("{path}: {e}"))?;
        for info in bmd.models() {
            let mesh = build_model_mesh(info).map_err(|e| format!("{path}: {e}"))?;
            assert!(!mesh.draws.is_empty(), "{path}");
            let bounds = mesh.bounds.ok_or_else(|| format!("{path}: empty mesh"))?;
            assert!(
                bounds.min.iter().chain(&bounds.max).all(|v| v.is_finite()),
                "{path}"
            );
            for draw in &mesh.draws {
                assert!(draw.indices.end as usize <= mesh.indices.len(), "{path}");
            }
            match mesh.indices {
                IndexData::U16(_) => assert!(mesh.vertices.len() <= 65_536),
                IndexData::U32(_) => wide_indices += 1,
            }
            ignored += mesh.ignored_commands;
            let own = bmd.textures().into_iter().collect::<Vec<_>>();
            let local = decode_material_textures(&mesh.materials, &own);
            let mut sources = own.clone();
            sources.extend(external.iter().map(|btx| &btx.tex0));
            let all = decode_material_textures(&mesh.materials, &sources);
            assert_eq!(local.failed + all.failed, 0, "{path}");
            textured[0] += mesh
                .materials
                .iter()
                .filter(|m| m.texture.is_some())
                .count() as u32;
            textured[1] += textured_count(&local);
            textured[2] += textured_count(&all);
            models += 1;
        }
    }
    println!("models {models} wide {wide_indices} ignored {ignored} bound {textured:?}");
    assert_eq!(models, 1_069);
    assert_eq!(wide_indices, 0);
    assert_eq!(textured[0], textured[2]);
    Ok(())
}

#[test]
fn timestamp_delta_uses_the_queue_period_and_rejects_reversed_ticks() {
    assert_eq!(
        playdqmj1_gfx::timestamp_delta_ms(1_000, 2_501_000, 1.0),
        Some(2.5)
    );
    assert_eq!(
        playdqmj1_gfx::timestamp_delta_ms(0, 100_000, 83.333),
        Some(8.3333)
    );
    assert_eq!(playdqmj1_gfx::timestamp_delta_ms(10, 5, 1.0), None);
    assert_eq!(playdqmj1_gfx::timestamp_delta_ms(0, 5, 0.0), None);
    assert_eq!(playdqmj1_gfx::timestamp_delta_ms(0, 5, f32::NAN), None);
}

#[test]
fn accounted_texel_sizes_match_the_wgpu_format_table() {
    assert_eq!(
        playdqmj1_gfx::COLOR_TEXTURE_FORMAT.block_copy_size(None),
        u32::try_from(playdqmj1_gfx::COLOR_TEXEL_BYTES).ok()
    );
    assert_eq!(
        playdqmj1_gfx::DEPTH_FORMAT.block_copy_size(None),
        u32::try_from(playdqmj1_gfx::DEPTH_TEXEL_BYTES).ok()
    );
}
