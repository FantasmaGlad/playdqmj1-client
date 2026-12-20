use bytemuck::{Pod, Zeroable};
use playdqmj1_core::formats::g3d::nsbmd::ModelInfo;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecodedMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrimKind {
    Triangles,
    Quads,
    TriangleStrip,
    QuadStrip,
}

struct GxBuilder {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
    prim: Option<PrimKind>,
    prim_verts: Vec<Vertex>,
    out_verts: Vec<Vertex>,
    out_indices: Vec<u32>,
}

impl GxBuilder {
    fn new() -> Self {
        Self {
            pos: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            color: [1.0, 1.0, 1.0, 1.0],
            prim: None,
            prim_verts: Vec::new(),
            out_verts: Vec::new(),
            out_indices: Vec::new(),
        }
    }

    fn emit_vertex(&mut self) {
        self.prim_verts.push(Vertex {
            position: self.pos,
            normal: self.normal,
            uv: self.uv,
            color: self.color,
        });
    }

    fn flush_primitive(&mut self) {
        let Some(kind) = self.prim.take() else {
            return;
        };
        let base = self.out_verts.len() as u32;
        let count = self.prim_verts.len() as u32;
        self.out_verts.extend_from_slice(&self.prim_verts);
        self.prim_verts.clear();
        match kind {
            PrimKind::Triangles => {
                let mut i = 0u32;
                while i + 2 < count {
                    self.out_indices
                        .extend_from_slice(&[base + i, base + i + 1, base + i + 2]);
                    i += 3;
                }
            }
            PrimKind::Quads => {
                let mut i = 0u32;
                while i + 3 < count {
                    self.out_indices.extend_from_slice(&[
                        base + i,
                        base + i + 1,
                        base + i + 2,
                        base + i,
                        base + i + 2,
                        base + i + 3,
                    ]);
                    i += 4;
                }
            }
            PrimKind::TriangleStrip => {
                for i in 2..count {
                    if i % 2 == 0 {
                        self.out_indices
                            .extend_from_slice(&[base + i - 2, base + i - 1, base + i]);
                    } else {
                        self.out_indices
                            .extend_from_slice(&[base + i - 1, base + i - 2, base + i]);
                    }
                }
            }
            PrimKind::QuadStrip => {
                let mut i = 0u32;
                while i + 3 < count {
                    self.out_indices.extend_from_slice(&[
                        base + i,
                        base + i + 1,
                        base + i + 2,
                        base + i + 2,
                        base + i + 1,
                        base + i + 3,
                    ]);
                    i += 2;
                }
            }
        }
    }
}

pub fn decode_gx_commands(bytes: &[u8], pos_scale: f32) -> DecodedMesh {
    let mut builder = GxBuilder::new();
    let mut cursor = 0usize;
    while cursor + 4 <= bytes.len() {
        let cmds = [
            bytes[cursor],
            bytes[cursor + 1],
            bytes[cursor + 2],
            bytes[cursor + 3],
        ];
        cursor += 4;
        for cmd in cmds {
            let Some(words) = gx_param_words(cmd) else {
                cursor = bytes.len();
                break;
            };
            let need = words * 4;
            let Some(params) = bytes.get(cursor..cursor + need) else {
                cursor = bytes.len();
                break;
            };
            cursor += need;
            apply_gx_cmd(&mut builder, cmd, params, pos_scale);
        }
    }
    builder.flush_primitive();
    DecodedMesh {
        vertices: builder.out_verts,
        indices: builder.out_indices,
    }
}

pub fn decode_model_mesh(model: &ModelInfo<'_>) -> DecodedMesh {
    let raw = model.raw;
    if raw.len() < 40 {
        return DecodedMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
    }
    let poly_off = read_u32(raw, 12) as usize;
    let pos_scale_shift = read_u32(raw, 28).cast_signed();
    let pos_scale = 2.0f32.powi(pos_scale_shift.clamp(-12, 12));
    let Some(poly_section) = raw.get(poly_off..) else {
        return DecodedMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
    };
    let Some(dl_slice) = find_first_display_list(poly_section) else {
        return DecodedMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
    };
    decode_gx_commands(dl_slice, pos_scale)
}

fn find_first_display_list(poly_section: &[u8]) -> Option<&[u8]> {
    if poly_section.len() < 16 {
        return None;
    }
    let count = usize::from(*poly_section.get(1)?);
    if count == 0 {
        return None;
    }
    let data_hdr = usize::from(read_u16(poly_section, 6));
    let entry_size = usize::from(read_u16(poly_section, data_hdr));
    if entry_size < 4 {
        return None;
    }
    let entry_off = read_u32(poly_section, data_hdr + 4) as usize;
    let hdr = poly_section.get(entry_off..entry_off + 16)?;
    let dl_rel = read_u32(hdr, 8) as usize;
    let dl_size = read_u32(hdr, 12) as usize;
    let start = entry_off.checked_add(dl_rel)?;
    let end = start.checked_add(dl_size)?;
    poly_section.get(start..end)
}

fn gx_param_words(cmd: u8) -> Option<usize> {
    match cmd {
        0x00 | 0x11 | 0x41 => Some(0),
        0x10 | 0x12 | 0x13 | 0x14 | 0x20 | 0x21 | 0x22 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28
        | 0x29 | 0x2A | 0x2B | 0x30 | 0x31 | 0x32 | 0x33 | 0x34 | 0x40 => Some(1),
        0x23 => Some(2),
        0x1B | 0x1C => Some(3),
        0x17 | 0x19 => Some(9),
        0x18 | 0x1A => Some(12),
        0x16 => Some(16),
        _ => None,
    }
}

fn apply_gx_cmd(builder: &mut GxBuilder, cmd: u8, params: &[u8], scale: f32) {
    match cmd {
        0x20 => {
            let c = read_u32(params, 0);
            builder.color = [
                ((c & 0x1F) as f32) / 31.0,
                (((c >> 5) & 0x1F) as f32) / 31.0,
                (((c >> 10) & 0x1F) as f32) / 31.0,
                1.0,
            ];
        }
        0x21 => {
            let n = read_u32(params, 0);
            builder.normal = [
                sign_ext_10(n) as f32 / 512.0,
                sign_ext_10(n >> 10) as f32 / 512.0,
                sign_ext_10(n >> 20) as f32 / 512.0,
            ];
        }
        0x22 => {
            let t = read_u32(params, 0);
            builder.uv = [
                f32::from((t & 0xFFFF) as i16) / 16.0,
                f32::from(((t >> 16) & 0xFFFF) as i16) / 16.0,
            ];
        }
        0x23 => {
            let w0 = read_u32(params, 0);
            let w1 = read_u32(params, 4);
            builder.pos = [
                f32::from((w0 & 0xFFFF) as i16) * scale / 4096.0,
                f32::from(((w0 >> 16) & 0xFFFF) as i16) * scale / 4096.0,
                f32::from((w1 & 0xFFFF) as i16) * scale / 4096.0,
            ];
            builder.emit_vertex();
        }
        0x24 => {
            let w = read_u32(params, 0);
            builder.pos = [
                (sign_ext_10(w) as f32) * scale / 64.0,
                (sign_ext_10(w >> 10) as f32) * scale / 64.0,
                (sign_ext_10(w >> 20) as f32) * scale / 64.0,
            ];
            builder.emit_vertex();
        }
        0x25 => {
            let w = read_u32(params, 0);
            builder.pos[0] = f32::from((w & 0xFFFF) as i16) * scale / 4096.0;
            builder.pos[1] = f32::from(((w >> 16) & 0xFFFF) as i16) * scale / 4096.0;
            builder.emit_vertex();
        }
        0x26 => {
            let w = read_u32(params, 0);
            builder.pos[0] = f32::from((w & 0xFFFF) as i16) * scale / 4096.0;
            builder.pos[2] = f32::from(((w >> 16) & 0xFFFF) as i16) * scale / 4096.0;
            builder.emit_vertex();
        }
        0x27 => {
            let w = read_u32(params, 0);
            builder.pos[1] = f32::from((w & 0xFFFF) as i16) * scale / 4096.0;
            builder.pos[2] = f32::from(((w >> 16) & 0xFFFF) as i16) * scale / 4096.0;
            builder.emit_vertex();
        }
        0x28 => {
            let w = read_u32(params, 0);
            builder.pos[0] += (sign_ext_10(w) as f32) * scale / 4096.0;
            builder.pos[1] += (sign_ext_10(w >> 10) as f32) * scale / 4096.0;
            builder.pos[2] += (sign_ext_10(w >> 20) as f32) * scale / 4096.0;
            builder.emit_vertex();
        }
        0x40 => {
            builder.flush_primitive();
            let mode = read_u32(params, 0) & 3;
            builder.prim = Some(match mode {
                0 => PrimKind::Triangles,
                1 => PrimKind::Quads,
                2 => PrimKind::TriangleStrip,
                _ => PrimKind::QuadStrip,
            });
        }
        0x41 => builder.flush_primitive(),
        _ => {}
    }
}

fn sign_ext_10(val: u32) -> i32 {
    let raw = (val & 0x3FF).cast_signed();
    if (raw & 0x200) != 0 { raw - 0x400 } else { raw }
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    bytes
        .get(offset..offset + 2)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    bytes
        .get(offset..offset + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
