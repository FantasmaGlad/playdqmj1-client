use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::formats::g3d::nsbtx::Nsbtx;
use playdqmj1_core::nds::Rom;
use playdqmj1_core::nds::fpk::FpkArchive;
use playdqmj1_gfx::{
    Camera, MAX_MODEL_MATRICES, MAX_MODEL_VERTICES, MAX_SKELETON_OPERATIONS, Mat4,
    MaterialTextures, TextureSource, build_model_mesh, decode_material_textures, portion_of,
};

#[test]
fn camera_view_projection_stays_finite() {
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
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn real_eur_rom_models_execute_their_render_commands() -> Result<(), String> {
    let path =
        std::env::var("PLAYDQMJ1_ROM_EUR").map_err(|err| format!("PLAYDQMJ1_ROM_EUR: {err}"))?;
    let bytes = std::fs::read(&path).map_err(|err| format!("{path}: {err}"))?;
    let rom = Rom::parse(&bytes).map_err(|e| format!("{e}"))?;
    let blobs = rom_blobs(&rom);
    let external: Vec<Nsbtx<'_>> = blobs
        .iter()
        .filter(|(_, data)| data.starts_with(b"BTX0"))
        .filter_map(|(_, data)| Nsbtx::parse(data).ok())
        .collect();
    let mut models = 0usize;
    let mut textured = [0u32; 3];
    let mut ignored = 0u32;
    let mut draws = [0usize; 2];
    let mut most = [0usize; 4];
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
            for (most, count) in most.iter_mut().zip([
                mesh.vertices.len(),
                mesh.indices.len(),
                mesh.skeleton.matrix_count(),
                mesh.skeleton.operation_count(),
            ]) {
                *most = count.max(*most);
            }
            draws[0] += mesh.draws.len();
            draws[1] += mesh.draws.iter().filter(|d| mesh.is_drawn(d)).count();
            for draw in &mesh.draws {
                assert!(draw.indices.end as usize <= mesh.indices.len(), "{path}");
            }
            ignored += mesh.ignored_commands;
            let own = bmd
                .textures()
                .map(|tex0| TextureSource { id: 0, tex0 })
                .into_iter()
                .collect::<Vec<_>>();
            let refused = |err| format!("{path}: {err}");
            let local = decode_material_textures(&mesh.materials, &own).map_err(refused)?;
            let mut sources = own.clone();
            let others = (1..).zip(&external);
            sources.extend(others.map(|(id, btx)| TextureSource {
                id,
                tex0: &btx.tex0,
            }));
            let all = decode_material_textures(&mesh.materials, &sources).map_err(refused)?;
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
    println!("models {models} ignored {ignored} bound {textured:?}");
    assert_eq!(models, 1_069);
    assert_eq!(most, [3_446, 6_906, 75, 403]);
    assert!(most[0] < MAX_MODEL_VERTICES && most[2] < MAX_MODEL_MATRICES);
    assert!(most[3] < MAX_SKELETON_OPERATIONS);
    assert_eq!(draws, [9_542, 7_688]);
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

#[test]
fn a_part_of_a_picture_stops_half_a_texel_before_what_was_not_drawn() {
    assert_eq!(portion_of((8, 4), (8, 4)), [0.0, 0.0, 0.0625, 0.125]);
    assert_eq!(portion_of((8, 4), (4, 3)), [0.5, 0.25, 0.5625, 0.375]);
}
