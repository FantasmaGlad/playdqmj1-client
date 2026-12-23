use playdqmj1_core::formats::g3d::nsbtx::Tex0;
use playdqmj1_gfx::{
    AddressMode, CullMode, MaterialState, TextureSource, decode_material_textures,
};

const HEADER: usize = 0x3C;
const TEXELS: usize = 8 * 8 / 2;
const SIXTEEN_COLORS: u32 = 3 << 26;
const RED: u16 = 31;
const BLUE: u16 = 31 << 10;

fn dictionary(name: &str, entry: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0, 1, 0, 0, 0, 0, 8, 0, entry.len() as u8, 0, 0, 0];
    bytes.extend(entry);
    bytes.extend(name.as_bytes());
    bytes.resize(bytes.len() + 16 - name.len(), 0);
    bytes
}

fn block(texture: &str, palette: &str, color: u16) -> Vec<u8> {
    let textures = dictionary(texture, &[SIXTEEN_COLORS.to_le_bytes(), [0; 4]].concat());
    let palettes = dictionary(palette, &[0; 4]);
    let palettes_at = HEADER + textures.len();
    let texels_at = palettes_at + palettes.len();
    let colors_at = texels_at + TEXELS;
    let colors = [0, color].into_iter().chain([0; 14]);
    let colors: Vec<u8> = colors.flat_map(u16::to_le_bytes).collect();
    let mut block = b"TEX0".to_vec();
    block.resize(HEADER, 0);
    for (at, value) in [
        (0x0C, TEXELS / 8),
        (0x0E, HEADER),
        (0x14, texels_at),
        (0x30, colors.len() / 8),
        (0x34, palettes_at),
        (0x38, colors_at),
    ] {
        block[at..at + 2].copy_from_slice(&(value as u16).to_le_bytes());
    }
    [block, textures, palettes, vec![0x11; TEXELS], colors].concat()
}

fn material(texture: &str, palette: &str) -> MaterialState {
    MaterialState {
        name: String::from("material"),
        texture: Some(String::from(texture)),
        palette: Some(String::from(palette)),
        width: 8,
        height: 8,
        address_s: AddressMode::Clamp,
        address_t: AddressMode::Clamp,
        cull: CullMode::None,
        alpha: 31,
        lights: 0,
        fog: false,
        diffuse: [31; 3],
        ambient: [0; 3],
        specular: [0; 3],
        emission: [0; 3],
        diffuse_is_vertex_color: true,
    }
}

#[test]
fn a_texture_takes_the_palette_of_its_own_file_before_the_one_of_another() -> Result<(), String> {
    let blocks = [block("one", "same", RED), block("two", "same", BLUE)];
    let parsed = blocks.iter().map(|block| Tex0::parse_block(block));
    let parsed: Vec<Tex0<'_>> = parsed
        .collect::<Result<_, _>>()
        .map_err(|err| err.to_string())?;
    let sources: Vec<TextureSource<'_>> = (10..)
        .zip(&parsed)
        .map(|(id, tex0)| TextureSource { id, tex0 })
        .collect();
    let materials = [
        material("one", "same"),
        material("two", "same"),
        material("two", "none"),
    ];
    let decoded = decode_material_textures(&materials, &sources).map_err(|err| err.to_string())?;
    let owners = decoded.images.iter().map(|image| {
        let palette = image.as_ref()?.id.palette?;
        Some(palette.0)
    });
    assert_eq!(owners.collect::<Vec<_>>(), [Some(10), Some(11), None]);
    let first = |index: usize| {
        let image = decoded.images[index].as_ref()?;
        image.image.pixels.first_chunk::<4>().copied()
    };
    assert_eq!(first(0), Some([255, 0, 0, 255]));
    assert_eq!(first(1), Some([0, 0, 255, 255]));
    Ok(())
}
