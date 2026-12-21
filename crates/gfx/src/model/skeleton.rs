use playdqmj1_core::formats::g3d::model::{FX_ONE, InverseBind, Node};
use playdqmj1_core::formats::g3d::sbc::BlendTerm;

use super::{MATRIX_STACK_SLOTS, MeshError};
use crate::math::Mat4;

const FX: f32 = FX_ONE as f32;
const BLEND_WEIGHT_ONE: f32 = 256.0;

pub fn fx(value: i32) -> f32 {
    value as f32 / FX
}

pub fn node_matrix(node: &Node<'_>) -> Mat4 {
    let r = node.rotation.map(|v| f32::from(v) / FX);
    let s = node.scale.map(fx);
    let t = node.translation.map(fx);
    Mat4([
        [r[0] * s[0], r[3] * s[0], r[6] * s[0], 0.0],
        [r[1] * s[1], r[4] * s[1], r[7] * s[1], 0.0],
        [r[2] * s[2], r[5] * s[2], r[8] * s[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ])
}

pub fn inverse_bind_matrix(bind: &InverseBind) -> Mat4 {
    let v = bind.position.map(fx);
    Mat4([
        [v[0], v[1], v[2], 0.0],
        [v[3], v[4], v[5], 0.0],
        [v[6], v[7], v[8], 0.0],
        [v[9], v[10], v[11], 1.0],
    ])
}

const fn address(slot: u8) -> usize {
    (slot as usize) & (MATRIX_STACK_SLOTS - 1)
}

#[derive(Debug, Clone)]
pub struct MatrixStack {
    slots: [Mat4; MATRIX_STACK_SLOTS],
}

impl MatrixStack {
    pub const fn new() -> Self {
        Self {
            slots: [Mat4::IDENTITY; MATRIX_STACK_SLOTS],
        }
    }

    pub const fn get(&self, slot: u8) -> Mat4 {
        self.slots[address(slot)]
    }

    pub const fn set(&mut self, slot: u8, matrix: Mat4) {
        self.slots[address(slot)] = matrix;
    }

    pub fn blend(
        &self,
        terms: impl Iterator<Item = BlendTerm>,
        inverse_binds: &[Mat4],
    ) -> Result<Mat4, MeshError> {
        let mut weighted = Vec::new();
        for term in terms {
            let bind = inverse_binds
                .get(usize::from(term.node))
                .ok_or(MeshError::InverseBind(term.node))?;
            let weight = f32::from(term.weight) / BLEND_WEIGHT_ONE;
            weighted.push((self.get(term.stack) * *bind, weight));
        }
        Ok(Mat4::weighted_sum(weighted))
    }
}
