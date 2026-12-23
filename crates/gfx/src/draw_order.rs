use crate::model::{CullMode, Draw, MaterialTexture, ModelMesh, OPAQUE_ALPHA};
use crate::pipeline::{MaterialUniforms, Phase, PipelineKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuDraw {
    pub key: PipelineKey,
    pub material: usize,
    pub indices: core::ops::Range<u32>,
}

impl GpuDraw {
    const fn state(&self) -> (PipelineKey, usize) {
        (self.key, self.material)
    }
}

#[derive(Debug, Default)]
pub struct SortedDraws {
    pub opaque: Vec<GpuDraw>,
    pub translucent: Vec<GpuDraw>,
}

impl SortedDraws {
    pub fn new(mesh: &ModelMesh, textures: &[Option<MaterialTexture>]) -> Self {
        let first_alike = first_alike(mesh, textures);
        let texture_of = |index: u8| textures.get(usize::from(index)).and_then(Option::as_ref);
        let mut draws = Self::default();
        for draw in mesh.draws.iter().filter(|draw| mesh.is_drawn(draw)) {
            let material = draw
                .material
                .and_then(|index| first_alike.get(usize::from(index)).copied())
                .unwrap_or(mesh.materials.len());
            let entry = |phase| gpu_draw(mesh, draw, phase, material);
            if mesh.material(draw).is_some_and(|m| m.alpha < OPAQUE_ALPHA) {
                draws.translucent.push(entry(Phase::Blended));
            } else if draw
                .material
                .and_then(texture_of)
                .is_some_and(|texture| texture.partial_alpha)
            {
                let phases = [Phase::Solid, Phase::Blended];
                draws.translucent.extend(phases.map(entry));
            } else {
                draws.opaque.push(entry(Phase::Opaque));
            }
        }
        draws.opaque.sort_by_key(GpuDraw::state);
        draws
    }

    pub fn pack(&mut self, indices: &[u16]) -> Vec<u16> {
        let mut packed = Vec::with_capacity(indices.len());
        for list in [&mut self.opaque, &mut self.translucent] {
            let mut merged: Vec<GpuDraw> = Vec::with_capacity(list.len());
            for mut draw in list.drain(..) {
                let start = packed.len() as u32;
                let range = draw.indices.start as usize..draw.indices.end as usize;
                packed.extend_from_slice(&indices[range]);
                draw.indices = start..packed.len() as u32;
                match merged.last_mut() {
                    Some(last) if last.state() == draw.state() => {
                        last.indices.end = draw.indices.end;
                    }
                    _ => merged.push(draw),
                }
            }
            *list = merged;
        }
        packed
    }
}

fn first_alike(mesh: &ModelMesh, textures: &[Option<MaterialTexture>]) -> Vec<usize> {
    let bound = |index: usize| {
        let material = &mesh.materials[index];
        (
            textures.get(index).and_then(Option::as_ref).map(|t| t.id),
            (material.address_s, material.address_t),
            MaterialUniforms::new(Some(material)),
        )
    };
    let all: Vec<_> = (0..mesh.materials.len()).map(bound).collect();
    all.iter()
        .enumerate()
        .map(|(index, one)| all.iter().position(|other| other == one).unwrap_or(index))
        .collect()
}

fn gpu_draw(mesh: &ModelMesh, draw: &Draw, phase: Phase, material: usize) -> GpuDraw {
    GpuDraw {
        key: PipelineKey {
            cull: mesh.material(draw).map_or(CullMode::None, |m| m.cull),
            phase,
        },
        material,
        indices: draw.indices.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AddressMode, MaterialState, Skeleton};

    const fn material(address_t: AddressMode, alpha: u8, cull: CullMode) -> MaterialState {
        MaterialState {
            name: String::new(),
            texture: None,
            palette: None,
            width: 8,
            height: 8,
            address_s: AddressMode::Clamp,
            address_t,
            cull,
            alpha,
            lights: 0,
            fog: false,
            diffuse: [0; 3],
            ambient: [0; 3],
            specular: [0; 3],
            emission: [0; 3],
            diffuse_is_vertex_color: false,
        }
    }

    fn sorted(materials: Vec<MaterialState>) -> SortedDraws {
        let draws = (0..).zip(&materials).map(|(index, _)| Draw {
            material: Some(index),
            indices: u32::from(index) * 3..u32::from(index) * 3 + 3,
        });
        let mesh = ModelMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            draws: draws.collect(),
            materials,
            bounds: None,
            skeleton: Skeleton::default(),
            ignored_commands: 0,
        };
        SortedDraws::new(&mesh, &[])
    }

    #[test]
    fn materials_share_a_group_only_when_they_repeat_alike() {
        let [clamp, repeat] = [AddressMode::Clamp, AddressMode::Repeat]
            .map(|mode| material(mode, OPAQUE_ALPHA, CullMode::None));
        let draws = sorted(vec![clamp.clone(), repeat, clamp]).opaque;
        let used: Vec<usize> = draws.iter().map(|draw| draw.material).collect();
        assert_eq!(used, [0, 0, 1]);
    }

    #[test]
    fn what_shines_through_keeps_the_order_of_the_model() {
        let materials = [CullMode::Front, CullMode::None, CullMode::Back]
            .map(|cull| material(AddressMode::Clamp, 16, cull));
        let draws = sorted(materials.to_vec()).translucent;
        let first: Vec<u32> = draws.iter().map(|draw| draw.indices.start).collect();
        assert_eq!(first, [0, 3, 6]);
    }
}
