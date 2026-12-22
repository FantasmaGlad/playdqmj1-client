use playdqmj1_engine::Key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3Shortcut {
    ToggleGraphs,
    CopySnapshotJson,
    ClearLog,
}

impl F3Shortcut {
    pub const fn from_key(key: Key) -> Option<Self> {
        match key {
            Key::Letter(b'P') => Some(Self::ToggleGraphs),
            Key::Letter(b'C') => Some(Self::CopySnapshotJson),
            Key::Letter(b'D') => Some(Self::ClearLog),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugFlags {
    pub visible: bool,
    pub show_graphs: bool,
}

impl Default for DebugFlags {
    fn default() -> Self {
        Self {
            visible: false,
            show_graphs: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct F3Chord {
    held: bool,
    used: bool,
}

impl F3Chord {
    pub const fn press(&mut self) {
        self.held = true;
        self.used = false;
    }

    pub const fn combine(&mut self, key: Key) -> Option<F3Shortcut> {
        if !self.held {
            return None;
        }
        let shortcut = F3Shortcut::from_key(key);
        if shortcut.is_some() {
            self.used = true;
        }
        shortcut
    }

    pub const fn release(&mut self) -> bool {
        let toggle = self.held && !self.used;
        self.held = false;
        self.used = false;
        toggle
    }
}
