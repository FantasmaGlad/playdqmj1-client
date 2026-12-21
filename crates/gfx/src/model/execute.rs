use playdqmj1_core::formats::g3d::gx::GxCommand;
use playdqmj1_core::formats::g3d::model::Polygon;
use playdqmj1_core::formats::g3d::nsbmd::ModelInfo;
use playdqmj1_core::formats::g3d::sbc::RenderCommand;

use super::material::{MaterialState, rgb555};
use super::primitive::PrimitiveAssembler;
use super::skeleton::{MatrixStack, fx, inverse_bind_matrix, node_matrix};
use super::{Bounds, Draw, IndexData, MeshError, ModelMesh, Vertex};
use crate::math::Mat4;

const GX_MTX_RESTORE: u8 = 0x14;
const GX_MTX_SCALE: u8 = 0x1B;
const GX_NORMAL_ONE: f32 = 512.0;
const GX_TEXCOORD_ONE: f32 = 16.0;
const POLY_ALPHA_MAX: u8 = 31;

struct Executor<'a> {
    polygons: Vec<Polygon<'a>>,
    nodes: Vec<Mat4>,
    inverse_binds: Vec<Mat4>,
    materials: Vec<MaterialState>,
    pos_scale: f32,
    stack: MatrixStack,
    current: Mat4,
    material: Option<u8>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    draws: Vec<Draw>,
    ignored: u32,
}

pub fn run(info: &ModelInfo<'_>) -> Result<ModelMesh, MeshError> {
    let mut exec = Executor {
        polygons: info.polygons()?,
        nodes: info.nodes()?.iter().map(node_matrix).collect(),
        inverse_binds: info
            .inverse_binds()?
            .iter()
            .map(inverse_bind_matrix)
            .collect(),
        materials: MaterialState::collect(&info.materials()?),
        pos_scale: fx(info.pos_scale()?),
        stack: MatrixStack::new(),
        current: Mat4::IDENTITY,
        material: None,
        vertices: Vec::new(),
        indices: Vec::new(),
        draws: Vec::new(),
        ignored: 0,
    };
    for command in info.render_commands()? {
        exec.apply(command?)?;
    }
    let bounds = bounds_of(&exec.vertices);
    let vertex_count = exec.vertices.len();
    Ok(ModelMesh {
        vertices: exec.vertices,
        indices: IndexData::from_wide(exec.indices, vertex_count),
        draws: exec.draws,
        materials: exec.materials,
        bounds,
        ignored_commands: exec.ignored,
    })
}

impl Executor<'_> {
    fn apply(&mut self, command: RenderCommand<'_>) -> Result<(), MeshError> {
        match command {
            RenderCommand::LoadMatrix { stack } => self.current = self.stack.get(stack),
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
                    self.current = self.stack.get(slot);
                }
                if let Some(slot) = store {
                    self.stack.set(slot, self.current);
                }
                self.ignored += 1;
            }
            RenderCommand::Blend { store, .. } => {
                self.current = self
                    .stack
                    .blend(command.blend_terms(), &self.inverse_binds)?;
                self.stack.set(store, self.current);
            }
            RenderCommand::PosScale { inverse } => {
                let scale = if inverse {
                    self.pos_scale.recip()
                } else {
                    self.pos_scale
                };
                self.current = self.current * Mat4::uniform_scale(scale);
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
            self.current = self.stack.get(slot);
        }
        let local = self
            .nodes
            .get(usize::from(node))
            .ok_or(MeshError::Node(node))?;
        self.current = self.current * *local;
        if let Some(slot) = store {
            self.stack.set(slot, self.current);
        }
        Ok(())
    }

    fn draw(&mut self, polygon: u8) -> Result<(), MeshError> {
        let commands = self
            .polygons
            .get(usize::from(polygon))
            .ok_or(MeshError::Polygon(polygon))?
            .commands();
        let material = self
            .material
            .and_then(|m| self.materials.get(usize::from(m)));
        let mut shape = ShapeState::new(self.current, material);
        let first = self.indices.len() as u32;
        for command in commands {
            shape.apply(command?, &self.stack, &mut self.vertices, &mut self.indices);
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
    matrix: Mat4,
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [u8; 4],
    inv_size: [f32; 2],
    assembler: PrimitiveAssembler,
    ignored: u32,
}

impl ShapeState {
    fn new(matrix: Mat4, material: Option<&MaterialState>) -> Self {
        let alpha = material.map_or(POLY_ALPHA_MAX, |m| m.alpha.min(POLY_ALPHA_MAX));
        let [r, g, b] = material.and_then(|m| m.diffuse).unwrap_or([255; 3]);
        let inv = |v: u16| if v == 0 { 0.0 } else { f32::from(v).recip() };
        Self {
            matrix,
            position: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [r, g, b, super::material::expand5(alpha)],
            inv_size: material.map_or([0.0; 2], |m| [inv(m.width), inv(m.height)]),
            assembler: PrimitiveAssembler::default(),
            ignored: 0,
        }
    }

    fn apply(
        &mut self,
        command: GxCommand<'_>,
        stack: &MatrixStack,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        let p = |v: i16| f32::from(v) / 4096.0;
        match command {
            GxCommand::Color { r, g, b } => {
                let [cr, cg, cb] = rgb555(u16::from(r) | u16::from(g) << 5 | u16::from(b) << 10);
                self.color = [cr, cg, cb, self.color[3]];
            }
            GxCommand::Normal { x, y, z } => {
                self.normal = [x, y, z].map(|v| f32::from(v) / GX_NORMAL_ONE);
            }
            GxCommand::TexCoord { s, t } => {
                self.uv = [
                    f32::from(s) / GX_TEXCOORD_ONE * self.inv_size[0],
                    f32::from(t) / GX_TEXCOORD_ONE * self.inv_size[1],
                ];
            }
            GxCommand::Vertex { x, y, z } => self.emit([p(x), p(y), p(z)], vertices),
            GxCommand::VertexXy { x, y } => self.emit([p(x), p(y), self.position[2]], vertices),
            GxCommand::VertexXz { x, z } => self.emit([p(x), self.position[1], p(z)], vertices),
            GxCommand::VertexYz { y, z } => self.emit([self.position[0], p(y), p(z)], vertices),
            GxCommand::VertexDiff { x, y, z } => {
                let [px, py, pz] = self.position;
                self.emit([px + p(x), py + p(y), pz + p(z)], vertices);
            }
            GxCommand::Begin(kind) => {
                self.assembler.finish(indices);
                self.assembler.begin(kind, vertices.len() as u32);
            }
            GxCommand::End => self.assembler.finish(indices),
            GxCommand::Other { opcode, params } => self.other(opcode, params, stack),
        }
    }

    fn other(&mut self, opcode: u8, params: &[u8], stack: &MatrixStack) {
        let word = |i: usize| {
            params
                .get(i * 4..i * 4 + 4)
                .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        match opcode {
            GX_MTX_RESTORE => self.matrix = stack.get(word(0).to_le_bytes()[0]),
            GX_MTX_SCALE => {
                let [x, y, z] = [0, 1, 2].map(|i| fx(word(i).cast_signed()));
                self.matrix = self.matrix * Mat4::axis_scale(x, y, z);
            }
            _ => self.ignored += 1,
        }
    }

    fn emit(&mut self, local: [f32; 3], vertices: &mut Vec<Vertex>) {
        self.position = local;
        if !self.assembler.is_open() {
            self.ignored += 1;
            return;
        }
        vertices.push(Vertex {
            position: self.matrix.transform_point(local),
            normal: self.matrix.transform_vector(self.normal),
            uv: self.uv,
            color: self.color,
        });
        self.assembler.push_vertex();
    }
}

fn bounds_of(vertices: &[Vertex]) -> Option<Bounds> {
    let first = vertices.first()?.position;
    let mut bounds = Bounds {
        min: first,
        max: first,
    };
    for vertex in vertices {
        for axis in 0..3 {
            bounds.min[axis] = bounds.min[axis].min(vertex.position[axis]);
            bounds.max[axis] = bounds.max[axis].max(vertex.position[axis]);
        }
    }
    Some(bounds)
}
