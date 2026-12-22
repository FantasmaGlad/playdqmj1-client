use std::collections::HashMap;

use crate::context::GpuContext;
use crate::gpu_model::{GpuModel, UpscaleBudget};
use crate::gpu_texture::TextureCache;
use crate::model::{MaterialTexture, ModelMesh};
use crate::pipeline::{DsPipeline, FilterMode};

const BUDGET_BYTES: u64 = 128 << 20;
const UPSCALE_COST_PER_FRAME: u64 = 1 << 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModelId {
    pub rom: u32,
    pub index: u32,
}

#[derive(Debug)]
struct Entry {
    model: Option<GpuModel>,
    last_used: u64,
    borrowed: [bool; FilterMode::ALL.len()],
}

#[derive(Debug)]
pub struct ModelCache {
    entries: HashMap<ModelId, Entry>,
    textures: TextureCache,
    frame: u64,
}

impl ModelCache {
    pub fn new(ctx: &GpuContext) -> Self {
        Self {
            entries: HashMap::new(),
            textures: TextureCache::new(ctx),
            frame: 0,
        }
    }

    pub fn contains(&self, id: ModelId) -> bool {
        self.entries.contains_key(&id)
    }

    pub fn insert(
        &mut self,
        ctx: &GpuContext,
        id: ModelId,
        mesh: &ModelMesh,
        textures: &[Option<MaterialTexture>],
    ) {
        let entry = Entry {
            model: GpuModel::upload(ctx, &mut self.textures, id.rom, mesh, textures),
            last_used: self.frame,
            borrowed: [false; FilterMode::ALL.len()],
        };
        self.entries.insert(id, entry);
        self.make_room(0);
    }

    pub const fn begin_frame(&mut self) {
        self.frame += 1;
    }

    pub fn touch(
        &mut self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        id: ModelId,
        filter: FilterMode,
    ) -> bool {
        let Some(entry) = self.entries.get_mut(&id) else {
            return false;
        };
        entry.last_used = self.frame;
        entry.borrowed[filter.index()] = false;
        if let Some(model) = entry.model.as_mut() {
            model.add_filter(ctx, pipeline, filter);
        }
        true
    }

    pub fn borrow_filter(
        &mut self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        ids: impl Iterator<Item = ModelId> + Clone,
        filter: FilterMode,
    ) -> bool {
        for id in ids.clone() {
            let Some(entry) = self.entries.get_mut(&id) else {
                return false;
            };
            if let Some(model) = entry.model.as_mut()
                && !model.has_filter(filter)
            {
                model.add_filter(ctx, pipeline, filter);
                entry.borrowed[filter.index()] = true;
            }
        }
        if filter != FilterMode::Detailed {
            return true;
        }
        self.upscale(ctx, pipeline, ids.clone());
        self.is_detailed(ids)
    }

    pub fn return_filters(&mut self) {
        for entry in self.entries.values_mut() {
            let borrowed = core::mem::take(&mut entry.borrowed);
            let Some(model) = entry.model.as_mut() else {
                continue;
            };
            for filter in FilterMode::ALL {
                if borrowed[filter.index()] {
                    model.drop_filter(filter);
                }
            }
        }
        self.textures.drop_unused();
    }

    pub fn upscale_textures(
        &mut self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        ids: impl Iterator<Item = ModelId> + Clone,
    ) {
        if !self.is_detailed(ids.clone()) {
            self.upscale(ctx, pipeline, ids);
        }
    }

    fn is_detailed(&self, ids: impl Iterator<Item = ModelId>) -> bool {
        let mut models = ids.filter_map(|id| self.get(id));
        models.all(GpuModel::is_detailed)
    }

    fn upscale(
        &mut self,
        ctx: &GpuContext,
        pipeline: &mut DsPipeline,
        ids: impl Iterator<Item = ModelId>,
    ) {
        let descriptor = wgpu::CommandEncoderDescriptor {
            label: Some("ds_texture_upscale"),
        };
        let mut encoder = ctx.device.create_command_encoder(&descriptor);
        let mut cost = UPSCALE_COST_PER_FRAME;
        for id in ids {
            let waiting = self.get(id).filter(|model| !model.is_detailed());
            let Some(missing) = waiting.map(|model| model.missing_bytes(&self.textures)) else {
                continue;
            };
            self.make_room(missing);
            let mut budget = UpscaleBudget {
                cost,
                bytes: BUDGET_BYTES.saturating_sub(self.bytes()),
                may_grow: self.entries.values().any(|e| e.last_used < self.frame),
            };
            let entry = self.entries.get_mut(&id);
            let Some(model) = entry.and_then(|entry| entry.model.as_mut()) else {
                continue;
            };
            let shared = (&mut *pipeline, &mut self.textures);
            model.upscale_textures(ctx, shared, &mut encoder, &mut budget);
            cost = budget.cost;
            let over = model.over_budget();
            if over > 0 && model.is_detailed() {
                ctx.errors.push(over_budget(id, over));
            }
        }
        if cost < UPSCALE_COST_PER_FRAME {
            ctx.queue.submit([encoder.finish()]);
        }
    }

    pub fn get(&self, id: ModelId) -> Option<&GpuModel> {
        self.entries.get(&id)?.model.as_ref()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn texture_count(&self) -> usize {
        self.textures.len()
    }

    pub fn bytes(&self) -> u64 {
        let models = self.entries.values().flat_map(|entry| &entry.model);
        models.map(GpuModel::buffer_bytes).sum::<u64>() + self.textures.bytes()
    }

    fn make_room(&mut self, bytes: u64) {
        while self.bytes() + bytes > BUDGET_BYTES {
            let idle = self
                .entries
                .iter()
                .filter(|(_, entry)| entry.last_used + 1 < self.frame)
                .min_by_key(|(id, entry)| (entry.last_used, **id))
                .map(|(id, _)| *id);
            let Some(id) = idle else {
                return;
            };
            self.entries.remove(&id);
            self.textures.drop_unused();
        }
    }
}

fn over_budget(id: ModelId, materials: usize) -> String {
    let (ModelId { rom, index }, budget) = (id, BUDGET_BYTES >> 20);
    format!(
        "model {index} of rom {rom}: {materials} materials without an upscaled texture, \
         the models would take more than {budget} MiB"
    )
}
