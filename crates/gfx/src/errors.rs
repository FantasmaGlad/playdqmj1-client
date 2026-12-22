use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const MAX_PENDING_ERRORS: usize = 16;

#[derive(Debug, Default)]
struct Pending {
    messages: VecDeque<String>,
    repeated: u32,
    dropped: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ErrorQueue {
    pending: Arc<Mutex<Pending>>,
}

impl ErrorQueue {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, message: String) {
        let mut pending = self.lock();
        if pending.messages.back() == Some(&message) {
            pending.repeated = pending.repeated.saturating_add(1);
        } else if pending.messages.len() == MAX_PENDING_ERRORS {
            pending.dropped = pending.dropped.saturating_add(1);
        } else {
            pending.messages.push_back(message);
        }
    }

    pub fn drain(&self, out: &mut Vec<String>) {
        let mut pending = self.lock();
        out.extend(pending.messages.drain(..));
        for (count, what) in [
            (core::mem::take(&mut pending.repeated), "repeated"),
            (core::mem::take(&mut pending.dropped), "not kept"),
        ] {
            if count > 0 {
                out.push(format!("{count} more gpu errors {what}"));
            }
        }
    }
}
