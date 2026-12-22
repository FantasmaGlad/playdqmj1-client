use playdqmj1_core::formats::g3d::gx::Primitive;

#[derive(Debug, Default)]
pub struct PrimitiveAssembler {
    kind: Option<Primitive>,
    first: u16,
    count: u16,
}

impl PrimitiveAssembler {
    pub const fn begin(&mut self, kind: Primitive, first: u16) {
        self.kind = Some(kind);
        self.first = first;
        self.count = 0;
    }

    pub const fn push_vertex(&mut self) {
        if self.kind.is_some() {
            self.count += 1;
        }
    }

    pub const fn is_open(&self) -> bool {
        self.kind.is_some()
    }

    pub fn finish(&mut self, out: &mut Vec<u16>) {
        let Some(kind) = self.kind.take() else {
            return;
        };
        let base = self.first;
        let count = self.count;
        match kind {
            Primitive::Triangles => {
                for i in (0..count.saturating_sub(2)).step_by(3) {
                    out.extend_from_slice(&[base + i, base + i + 1, base + i + 2]);
                }
            }
            Primitive::Quads => {
                for i in (0..count.saturating_sub(3)).step_by(4) {
                    let q = base + i;
                    out.extend_from_slice(&[q, q + 1, q + 2, q, q + 2, q + 3]);
                }
            }
            Primitive::TriangleStrip => {
                for i in 2..count {
                    let v = base + i;
                    if i % 2 == 0 {
                        out.extend_from_slice(&[v - 2, v - 1, v]);
                    } else {
                        out.extend_from_slice(&[v - 1, v - 2, v]);
                    }
                }
            }
            Primitive::QuadStrip => {
                for i in (0..count.saturating_sub(3)).step_by(2) {
                    let q = base + i;
                    out.extend_from_slice(&[q, q + 1, q + 2, q + 2, q + 1, q + 3]);
                }
            }
        }
    }
}
