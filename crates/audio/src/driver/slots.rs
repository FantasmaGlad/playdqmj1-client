const CAPACITY: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotList {
    slots: [u8; CAPACITY],
    len: u8,
}

impl SlotList {
    pub const fn new() -> Self {
        Self {
            slots: [0; CAPACITY],
            len: 0,
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.slots[..usize::from(self.len)]
    }

    pub fn first(&self) -> Option<usize> {
        self.as_slice().first().copied().map(usize::from)
    }

    pub fn push(&mut self, slot: u8) {
        self.insert(usize::from(self.len), slot);
    }

    pub fn insert(&mut self, at: usize, slot: u8) {
        let len = usize::from(self.len);
        if len < CAPACITY && at <= len {
            self.slots.copy_within(at..len, at + 1);
            self.slots[at] = slot;
            self.len += 1;
        }
    }

    pub fn remove(&mut self, slot: u8) {
        if let Some(at) = self.as_slice().iter().position(|&kept| kept == slot) {
            self.slots.copy_within(at + 1..usize::from(self.len), at);
            self.len -= 1;
        }
    }

    pub const fn clear(&mut self) {
        self.len = 0;
    }
}
