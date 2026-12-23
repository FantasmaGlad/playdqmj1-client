use crate::recovery::Recovery;

pub(super) const REST_MS: f32 = 60_000.0;

#[derive(Debug)]
pub(super) struct Attempts {
    retry: Recovery,
    is_due: bool,
    rested_ms: f32,
}

impl Default for Attempts {
    fn default() -> Self {
        Self {
            retry: Recovery::default(),
            is_due: true,
            rested_ms: 0.0,
        }
    }
}

impl Attempts {
    pub(super) const fn is_due(&self) -> bool {
        self.is_due
    }

    pub(super) const fn are_abandoned(&self) -> bool {
        self.retry.is_exhausted()
    }

    pub(super) fn wait(&mut self, elapsed_ms: f32) {
        if !self.retry.is_exhausted() {
            self.is_due = self.retry.due(elapsed_ms);
            return;
        }
        self.rested_ms += elapsed_ms.max(0.0);
        self.is_due = self.rested_ms >= REST_MS;
    }

    pub(super) fn fail(&mut self) {
        self.retry.fail();
        self.is_due = false;
        self.rested_ms = 0.0;
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}
