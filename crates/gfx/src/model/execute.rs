use playdqmj1_core::formats::g3d::gx::GxCommand;
use playdqmj1_core::formats::g3d::model::Polygon;
use playdqmj1_core::formats::g3d::nsbmd::ModelInfo;
use playdqmj1_core::formats::g3d::sbc::RenderCommand;

use super::material::{MaterialState, OPAQUE_ALPHA, expand5};
use super::primitive::PrimitiveAssembler;
use crate::math::Mat4;

use super::skeleton::{Joint, Palette, SkeletonBuilder, fx};
use super::{
    Bounds, Draw, FARTHEST_POSITION, MAX_MODEL_COMMANDS, MAX_MODEL_VERTICES, MeshError, ModelMesh,
    Vertex,
};

const GX_MTX_RESTORE: u8 = 0x14;
const GX_MTX_SCALE: u8 = 0x1B;
const GX_NORMAL_ONE: f32 = 512.0;
const GX_TEXCOORD_ONE: f32 = 16.0;
const WHITE: [u8; 3] = [31; 3];
const _: () = assert!(MAX_MODEL_VERTICES <= u16::MAX as usize);

struct Executor<'a> {
    polygons: Vec<Polygon<'a>>,
    materials: Vec<MaterialState>,
    pos_scale: f32,
    skeleton: SkeletonBuilder,
    material: Option<u8>,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
    draws: Vec<Draw>,
    ignored: u32,
    commands: usize,
}

pub fn run(info: &ModelInfo<'_>) -> Result<ModelMesh, MeshError> {
    let mut exec = Executor {
        polygons: info.polygons()?,
        materials: MaterialState::collect(&info.materials()?),
        pos_scale: fx(info.pos_scale()?),
        skeleton: SkeletonBuilder::new(
            info.nodes()?.iter().map(Joint::of_node).collect(),
            info.inverse_binds()?.iter().map(Joint::of_bind).collect(),
        ),
        material: None,
        vertices: Vec::new(),
        indices: Vec::new(),
        draws: Vec::new(),
        ignored: 0,
        commands: 0,
    };
    for command in info.render_commands()? {
        exec.apply(command?)?;
    }
    let mut mesh = ModelMesh {
        vertices: exec.vertices,
        indices: exec.indices,
        draws: exec.draws,
        materials: exec.materials,
        bounds: None,
        skeleton: exec.skeleton.finish()?,
        ignored_commands: exec.ignored,
    };
    mesh.bounds = drawn_bounds(&mesh)?;
    Ok(mesh)
}

impl Executor<'_> {
    fn spend(&mut self, commands: usize) -> Result<(), MeshError> {
        self.commands = self.commands.saturating_add(commands);
        if self.commands > MAX_MODEL_COMMANDS {
            return Err(MeshError::Commands(MAX_MODEL_COMMANDS));
        }
        Ok(())
    }

    fn apply(&mut self, command: RenderCommand<'_>) -> Result<(), MeshError> {
        self.spend(1 + command.blend_terms().count())?;
        match command {
            RenderCommand::LoadMatrix { stack } => self.skeleton.load(stack),
            RenderCommand::Material { material } => {
                if usize::from(material) >= self.materials.len() {
                    return Err(MeshError::Material(material));
                }
                self.material = Some(material);
            }
            RenderCommand::Shape { polygon } => self.draw(polygon)?,
            RenderCommand::Node {
                node, store, load, ..
            } => self.multiply_node(node, store, load)?,
            RenderCommand::Billboard { store, load, .. } => {
                if let Some(slot) = load {
                    self.skeleton.load(slot);
                }
                if let Some(slot) = store {
                    self.skeleton.store(slot);
                }
                self.ignored += 1;
            }
            RenderCommand::Blend { store, .. } => {
                self.skeleton.blend(command.blend_terms())?;
                self.skeleton.store(store);
            }
            RenderCommand::PosScale { inverse } => {
                let scale = if inverse {
                    self.pos_scale.recip()
                } else {
                    self.pos_scale
                };
                self.skeleton.scale(scale);
            }
            RenderCommand::EnvironmentMap { .. } | RenderCommand::ProjectionMap { .. } => {
                self.ignored += 1;
            }
            RenderCommand::Nop | RenderCommand::End | RenderCommand::Visibility { .. } => {}
        }
        Ok(())
    }

    fn multiply_node(
        &mut self,
        node: u8,
        store: Option<u8>,
        load: Option<u8>,
    ) -> Result<(), MeshError> {
        if let Some(slot) = load {
            self.skeleton.load(slot);
        }
        self.skeleton.node(node)?;
        if let Some(slot) = store {
            self.skeleton.store(slot);
        }
        Ok(())
    }

    fn draw(&mut self, polygon: u8) -> Result<(), MeshError> {
        let polygon = *self
            .polygons
            .get(usize::from(polygon))
            .ok_or(MeshError::Polygon(polygon))?;
        self.spend(polygon.display_list.len())?;
        let material = self
            .material
            .and_then(|m| self.materials.get(usize::from(m)));
        let mut shape = ShapeState::new(material);
        self.skeleton.begin_shape();
        let first = self.indices.len() as u32;
        for command in polygon.commands() {
            shape.apply(
                command?,
                &mut self.skeleton,
                &mut self.vertices,
                &mut self.indices,
            )?;
        }
        shape.assembler.finish(&mut self.indices);
        self.ignored += shape.ignored;
        let end = self.indices.len() as u32;
        if end > first {
            self.push_draw(first..end);
        }
        Ok(())
    }

    fn push_draw(&mut self, indices: core::ops::Range<u32>) {
        if let Some(last) = self.draws.last_mut()
            && last.material == self.material
            && last.indices.end == indices.start
        {
            last.indices.end = indices.end;
            return;
        }
        self.draws.push(Draw {
            material: self.material,
            indices,
        });
    }
}

struct ShapeState {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [u8; 4],
    lit: bool,
    inv_size: [f32; 2],
    assembler: PrimitiveAssembler,
    ignored: u32,
}

impl ShapeState {
    fn new(material: Option<&MaterialState>) -> Self {
        let alpha = material.map_or(OPAQUE_ALPHA, |m| m.alpha.min(OPAQUE_ALPHA));
        let [r, g, b] = material
            .filter(|m| m.diffuse_is_vertex_color)
            .map_or(WHITE, |m| m.diffuse);
        let inv = |v: u16| if v == 0 { 0.0 } else { f32::from(v).recip() };
        Self {
            position: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [r, g, b, alpha].map(expand5),
            lit: false,
            inv_size: material.map_or([0.0; 2], |m| [inv(m.width), inv(m.height)]),
            assembler: PrimitiveAssembler::default(),
            ignored: 0,
        }
    }

    fn apply(
        &mut self,
        command: GxCommand<'_>,
        skeleton: &mut SkeletonBuilder,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u16>,
    ) -> Result<(), MeshError> {
        let p = |v: i16| f32::from(v) / 4096.0;
        match command {
            GxCommand::Color { r, g, b } => {
                self.color = [expand5(r), expand5(g), expand5(b), self.color[3]];
                self.lit = false;
            }
            GxCommand::Normal { x, y, z } => {
                self.normal = [x, y, z].map(|v| f32::from(v) / GX_NORMAL_ONE);
                self.lit = true;
            }
            GxCommand::TexCoord { s, t } => {
                self.uv = [
                    f32::from(s) / GX_TEXCOORD_ONE * self.inv_size[0],
                    f32::from(t) / GX_TEXCOORD_ONE * self.inv_size[1],
                ];
            }
            GxCommand::Vertex { x, y, z } => self.emit([p(x), p(y), p(z)], skeleton, vertices)?,
            GxCommand::VertexXy { x, y } => {
                self.emit([p(x), p(y), self.position[2]], skeleton, vertices)?;
            }
            GxCommand::VertexXz { x, z } => {
                self.emit([p(x), self.position[1], p(z)], skeleton, vertices)?;
            }
            GxCommand::VertexYz { y, z } => {
                self.emit([self.position[0], p(y), p(z)], skeleton, vertices)?;
            }
            GxCommand::VertexDiff { x, y, z } => {
                let [px, py, pz] = self.position;
                self.emit([px + p(x), py + p(y), pz + p(z)], skeleton, vertices)?;
            }
            GxCommand::Begin(kind) => {
                self.assembler.finish(indices);
                self.assembler.begin(kind, vertices.len() as u16);
            }
            GxCommand::End => self.assembler.finish(indices),
            GxCommand::Other { opcode, params } => self.other(opcode, params, skeleton),
        }
        Ok(())
    }

    fn other(&mut self, opcode: u8, params: &[u8], skeleton: &mut SkeletonBuilder) {
        let word = |i: usize| {
            params
                .get(i * 4..i * 4 + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        match opcode {
            GX_MTX_RESTORE => skeleton.shape_load(word(0).to_le_bytes()[0]),
            GX_MTX_SCALE => {
                skeleton.shape_scale([0, 1, 2].map(|i| fx(word(i).cast_signed())));
            }
            _ => self.ignored += 1,
        }
    }

    fn emit(
        &mut self,
        local: [f32; 3],
        skeleton: &mut SkeletonBuilder,
        vertices: &mut Vec<Vertex>,
    ) -> Result<(), MeshError> {
        self.position = local;
        if !self.assembler.is_open() {
            self.ignored += 1;
            return Ok(());
        }
        if vertices.len() == MAX_MODEL_VERTICES {
            return Err(MeshError::Vertices(MAX_MODEL_VERTICES));
        }
        vertices.push(Vertex {
            position: local,
            normal: self.normal,
            uv: self.uv,
            color: self.color,
            flags: [u8::from(self.lit), skeleton.shape_matrix()?, 0, 0],
        });
        self.assembler.push_vertex();
        Ok(())
    }
}

fn drawn_bounds(mesh: &ModelMesh) -> Result<Option<Bounds>, MeshError> {
    let mut palette = Palette::default();
    mesh.skeleton.palette(&[], Mat4::IDENTITY, &mut palette);
    let drawn = mesh.draws.iter().filter(|draw| mesh.is_drawn(draw));
    match bounds_of(mesh, &palette.positions, drawn)? {
        None => bounds_of(mesh, &palette.positions, mesh.draws.iter()),
        bounds => Ok(bounds),
    }
}

fn bounds_of<'a>(
    mesh: &ModelMesh,
    palette: &[Mat4],
    draws: impl Iterator<Item = &'a Draw>,
) -> Result<Option<Bounds>, MeshError> {
    let mut indices = draws.flat_map(|draw| draw.indices.clone());
    let position = |index: u32| {
        let vertex = &mesh.vertices[usize::from(mesh.indices[index as usize])];
        let position = palette[usize::from(vertex.flags[1])].transform_point(vertex.position);
        let near = position.iter().all(|axis| axis.abs() <= FARTHEST_POSITION);
        near.then_some(position).ok_or(MeshError::Position)
    };
    let Some(first) = indices.next() else {
        return Ok(None);
    };
    let first = position(first)?;
    let mut bounds = Bounds {
        min: first,
        max: first,
    };
    for index in indices {
        let position = position(index)?;
        for axis in 0..3 {
            bounds.min[axis] = bounds.min[axis].min(position[axis]);
            bounds.max[axis] = bounds.max[axis].max(position[axis]);
        }
    }
    Ok(Some(bounds))
}

#[cfg(test)]
mod tests {
    use playdqmj1_core::formats::g3d::gx::Primitive;

    use super::*;
    use crate::model::{AddressMode, CullMode, Joint, Palette};

    fn material(alpha: u8) -> MaterialState {
        MaterialState {
            name: String::from("material"),
            texture: None,
            palette: None,
            width: 32,
            height: 64,
            address_s: AddressMode::Clamp,
            address_t: AddressMode::Clamp,
            cull: CullMode::None,
            alpha,
            lights: 0,
            fog: false,
            diffuse: [1, 2, 3],
            ambient: [0; 3],
            specular: [0; 3],
            emission: [0; 3],
            diffuse_is_vertex_color: true,
        }
    }

    #[test]
    fn each_command_of_a_shape_sets_its_own_part_of_a_vertex() -> Result<(), MeshError> {
        let material = material(16);
        let mut skeleton = SkeletonBuilder::new(vec![Joint::IDENTITY], Vec::new());
        skeleton.begin_shape();
        let mut shape = ShapeState::new(Some(&material));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let one = 4_096i16;
        let scale = [2, 3, 5].map(|v| (v * i32::from(one)).to_le_bytes());
        for command in [
            GxCommand::Begin(Primitive::Triangles),
            GxCommand::Vertex {
                x: one,
                y: 2 * one,
                z: -3 * one,
            },
            GxCommand::Normal {
                x: 256,
                y: -128,
                z: 64,
            },
            GxCommand::TexCoord { s: 256, t: -512 },
            GxCommand::VertexXy {
                x: 4 * one,
                y: 5 * one,
            },
            GxCommand::Color { r: 31, g: 0, b: 16 },
            GxCommand::VertexXz {
                x: 6 * one,
                z: 7 * one,
            },
            GxCommand::Other {
                opcode: GX_MTX_SCALE,
                params: scale.as_flattened(),
            },
            GxCommand::VertexYz {
                y: -one,
                z: one / 2,
            },
            GxCommand::VertexDiff {
                x: one / 8,
                y: one / 4,
                z: -one / 2,
            },
        ] {
            shape.apply(command, &mut skeleton, &mut vertices, &mut indices)?;
        }
        let (tilted, alpha) = ([0.5, -0.25, 0.125], 132);
        let plain = |position, normal, uv, lit, matrix| Vertex {
            position,
            normal,
            uv,
            color: [8, 16, 24, alpha],
            flags: [u8::from(lit), matrix, 0, 0],
        };
        let painted = |position, matrix| Vertex {
            color: [255, 0, 132, alpha],
            ..plain(position, tilted, [0.5, -0.5], false, matrix)
        };
        let expected = [
            plain([1.0, 2.0, -3.0], [0.0, 1.0, 0.0], [0.0; 2], false, 0),
            plain([4.0, 5.0, -3.0], tilted, [0.5, -0.5], true, 0),
            painted([6.0, 5.0, 7.0], 0),
            painted([6.0, -1.0, 0.5], 1),
            painted([6.125, -0.75, 0.0], 1),
        ];
        assert_eq!(vertices, expected);
        let mut palette = Palette::default();
        skeleton
            .finish()?
            .palette(&[], Mat4::IDENTITY, &mut palette);
        let scaled = Mat4::axis_scale(2.0, 3.0, 5.0);
        assert_eq!(palette.positions, [Mat4::IDENTITY, scaled]);
        assert_eq!(palette.normals, [Mat4::IDENTITY; 2]);
        Ok(())
    }

    #[test]
    fn a_hidden_shape_does_not_move_the_camera_away() -> Result<(), MeshError> {
        let mut skeleton = SkeletonBuilder::new(vec![Joint::IDENTITY], Vec::new());
        skeleton.begin_shape();
        skeleton.shape_matrix()?;
        let at = |x: f32| Vertex {
            position: [x, 0.0, 0.0],
            normal: [0.0; 3],
            uv: [0.0; 2],
            color: [255; 4],
            flags: [0; 4],
        };
        let draw = |material, indices| Draw {
            material: Some(material),
            indices,
        };
        let mut mesh = ModelMesh {
            vertices: vec![at(1.0), at(100.0)],
            indices: vec![0, 1],
            draws: vec![draw(0, 0..1), draw(1, 1..2)],
            materials: vec![material(31), material(0)],
            bounds: None,
            skeleton: skeleton.finish()?,
            ignored_commands: 0,
        };
        let far = |mesh: &ModelMesh| drawn_bounds(mesh).map(|b| b.map(|b| b.max[0]));
        assert_eq!(far(&mesh)?, Some(1.0));
        mesh.materials[0].alpha = 0;
        assert_eq!(far(&mesh)?, Some(100.0));
        Ok(())
    }
}
