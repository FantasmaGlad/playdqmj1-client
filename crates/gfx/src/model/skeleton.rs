use playdqmj1_core::formats::g3d::model::{FX_ONE, InverseBind, Node};
use playdqmj1_core::formats::g3d::sbc::BlendTerm;

use super::{MATRIX_STACK_SLOTS, MAX_MODEL_MATRICES, MAX_SKELETON_OPERATIONS, MeshError};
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

#[derive(Debug, Clone, Copy, PartialEq)]
struct WeightedBone {
    slot: usize,
    inverse_bind: Mat4,
    weight: f32,
}

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Load(usize),
    Store(usize),
    Node(usize),
    Blend(Vec<WeightedBone>),
    Scale([f32; 3]),
    BeginShape,
    ShapeLoad(usize),
    ShapeScale([f32; 3]),
    Emit,
}

impl Step {
    const fn operations(&self) -> usize {
        match self {
            Self::Blend(bones) if !bones.is_empty() => bones.len(),
            _ => 1,
        }
    }
}

#[derive(Debug, Default)]
struct Needed {
    stack: [bool; MATRIX_STACK_SLOTS],
    current: bool,
    shape: bool,
}

impl Needed {
    fn before(&mut self, step: &Step) -> bool {
        use core::mem::take;
        match step {
            Step::Emit => {
                self.shape = true;
                true
            }
            Step::ShapeScale(_) => self.shape,
            Step::Node(_) | Step::Scale(_) => self.current,
            Step::BeginShape => {
                let used = take(&mut self.shape);
                self.current |= used;
                used
            }
            Step::ShapeLoad(slot) => {
                let used = take(&mut self.shape);
                self.stack[*slot] |= used;
                used
            }
            Step::Load(slot) => {
                let used = take(&mut self.current);
                self.stack[*slot] |= used;
                used
            }
            Step::Store(slot) => {
                let used = take(&mut self.stack[*slot]);
                self.current |= used;
                used
            }
            Step::Blend(bones) => {
                let used = take(&mut self.current);
                for bone in bones {
                    self.stack[bone.slot] |= used;
                }
                used
            }
        }
    }
}

fn useful(mut steps: Vec<Step>) -> Vec<Step> {
    let mut needed = Needed::default();
    steps.reverse();
    steps.retain(|step| needed.before(step));
    steps.reverse();
    steps.shrink_to_fit();
    steps
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    rest: Vec<Mat4>,
    steps: Vec<Step>,
    matrices: usize,
}

impl Skeleton {
    pub fn nodes(&self) -> &[Mat4] {
        &self.rest
    }

    pub const fn matrix_count(&self) -> usize {
        self.matrices
    }

    pub fn operation_count(&self) -> usize {
        self.steps.iter().map(Step::operations).sum()
    }

    pub fn palette(&self, nodes: &[Mat4], root: Mat4, out: &mut Vec<Mat4>) {
        let mut stack = [Mat4::IDENTITY; MATRIX_STACK_SLOTS];
        let mut current = Mat4::IDENTITY;
        let mut shape = Mat4::IDENTITY;
        for step in &self.steps {
            match step {
                Step::Load(slot) => current = stack[*slot],
                Step::Store(slot) => stack[*slot] = current,
                Step::Node(node) => {
                    let local = nodes.get(*node).unwrap_or(&self.rest[*node]);
                    current = current * *local;
                }
                Step::Blend(bones) => {
                    current = Mat4::weighted_sum(
                        bones
                            .iter()
                            .map(|bone| (stack[bone.slot] * bone.inverse_bind, bone.weight)),
                    );
                }
                Step::Scale([x, y, z]) => current = current * Mat4::axis_scale(*x, *y, *z),
                Step::BeginShape => shape = current,
                Step::ShapeLoad(slot) => shape = stack[*slot],
                Step::ShapeScale([x, y, z]) => shape = shape * Mat4::axis_scale(*x, *y, *z),
                Step::Emit => out.push(root * shape),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Origin {
    slot: Option<usize>,
    scale: Option<[f32; 3]>,
}

#[derive(Debug)]
pub struct SkeletonBuilder {
    skeleton: Skeleton,
    inverse_binds: Vec<Mat4>,
    emitted: Vec<(Origin, u8)>,
    current_slot: Option<usize>,
    origin: Option<Origin>,
    shape: Option<u8>,
}

impl SkeletonBuilder {
    pub fn new(rest: Vec<Mat4>, inverse_binds: Vec<Mat4>) -> Self {
        Self {
            skeleton: Skeleton {
                rest,
                ..Skeleton::default()
            },
            inverse_binds,
            emitted: Vec::new(),
            current_slot: None,
            origin: None,
            shape: None,
        }
    }

    pub fn finish(self) -> Result<Skeleton, MeshError> {
        let skeleton = Skeleton {
            steps: useful(self.skeleton.steps),
            ..self.skeleton
        };
        if skeleton.operation_count() > MAX_SKELETON_OPERATIONS {
            return Err(MeshError::Skeleton(MAX_SKELETON_OPERATIONS));
        }
        Ok(skeleton)
    }

    fn forget(&mut self, slot: Option<usize>) {
        self.emitted.retain(|(origin, _)| origin.slot != slot);
    }

    fn change_current(&mut self, step: Step) {
        self.current_slot = None;
        self.forget(None);
        self.skeleton.steps.push(step);
    }

    pub fn load(&mut self, slot: u8) {
        let slot = address(slot);
        self.change_current(Step::Load(slot));
        self.current_slot = Some(slot);
    }

    pub fn store(&mut self, slot: u8) {
        let slot = address(slot);
        self.forget(Some(slot));
        self.current_slot = Some(slot);
        self.skeleton.steps.push(Step::Store(slot));
    }

    pub fn node(&mut self, node: u8) -> Result<(), MeshError> {
        let index = usize::from(node);
        if index >= self.skeleton.rest.len() {
            return Err(MeshError::Node(node));
        }
        self.change_current(Step::Node(index));
        Ok(())
    }

    pub fn blend(&mut self, terms: impl Iterator<Item = BlendTerm>) -> Result<(), MeshError> {
        let bones = terms
            .map(|term| {
                let bind = self
                    .inverse_binds
                    .get(usize::from(term.node))
                    .ok_or(MeshError::InverseBind(term.node))?;
                Ok(WeightedBone {
                    slot: address(term.stack),
                    inverse_bind: *bind,
                    weight: f32::from(term.weight) / BLEND_WEIGHT_ONE,
                })
            })
            .collect::<Result<_, MeshError>>()?;
        self.change_current(Step::Blend(bones));
        Ok(())
    }

    pub fn scale(&mut self, factor: f32) {
        self.change_current(Step::Scale([factor; 3]));
    }

    pub fn begin_shape(&mut self) {
        self.origin = Some(Origin {
            slot: self.current_slot,
            scale: None,
        });
        self.shape = None;
        self.skeleton.steps.push(Step::BeginShape);
    }

    pub fn shape_load(&mut self, slot: u8) {
        let slot = address(slot);
        self.origin = Some(Origin {
            slot: Some(slot),
            scale: None,
        });
        self.shape = None;
        self.skeleton.steps.push(Step::ShapeLoad(slot));
    }

    pub fn shape_scale(&mut self, factors: [f32; 3]) {
        self.origin = self
            .origin
            .filter(|origin| origin.scale.is_none())
            .map(|origin| Origin {
                scale: Some(factors),
                ..origin
            });
        self.shape = None;
        self.skeleton.steps.push(Step::ShapeScale(factors));
    }

    pub fn shape_matrix(&mut self) -> Result<u8, MeshError> {
        if let Some(index) = self.shape {
            return Ok(index);
        }
        let known = self
            .emitted
            .iter()
            .find(|(origin, _)| Some(*origin) == self.origin)
            .map(|(_, index)| *index);
        let index = match known {
            Some(index) => index,
            None => self.emit()?,
        };
        self.shape = Some(index);
        Ok(index)
    }

    fn emit(&mut self) -> Result<u8, MeshError> {
        let index = u8::try_from(self.skeleton.matrices)
            .map_err(|_| MeshError::Matrices(MAX_MODEL_MATRICES))?;
        self.skeleton.matrices += 1;
        self.skeleton.steps.push(Step::Emit);
        self.emitted
            .extend(self.origin.map(|origin| (origin, index)));
        Ok(index)
    }
}
