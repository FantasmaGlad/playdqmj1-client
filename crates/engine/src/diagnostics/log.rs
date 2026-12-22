use std::collections::VecDeque;

pub const EVENT_LOG_LEN: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLog {
    lines: VecDeque<String>,
    revision: u64,
}

impl EventLog {
    pub fn push(&mut self, line: impl Into<String>) {
        if self.lines.len() == EVENT_LOG_LEN {
            self.lines.pop_front();
        }
        self.lines.push_back(line.into());
        self.revision += 1;
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    pub fn lines(&self) -> impl DoubleEndedIterator<Item = &str> + ExactSizeIterator {
        self.lines.iter().map(String::as_str)
    }

    pub const fn revision(&self) -> u64 {
        self.revision
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}
