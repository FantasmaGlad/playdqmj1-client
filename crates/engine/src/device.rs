use core::fmt;
use core::future::Future;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};

use playdqmj1_gfx::{AdapterChoice, GpuContext, Swapchain};

use crate::display::DisplayError;
use crate::recovery::Recovery;
use crate::windows::SurfaceSource;

#[derive(Debug)]
pub struct OpenedDevice {
    pub ctx: GpuContext,
    pub swapchain: Box<dyn Swapchain>,
}

const LONGEST_OPENING_MS: f32 = 10_000.0;
const LONGEST_STEP_MS: f32 = 1_000.0;
const STEADY_MS: f32 = 5_000.0;

type Opening = Pin<Box<dyn Future<Output = Result<OpenedDevice, DisplayError>>>>;

pub async fn open_device(
    source: SurfaceSource,
    adapter: AdapterChoice,
) -> Result<OpenedDevice, DisplayError> {
    let instance = GpuContext::detect_instance(source.display(), source.backends()).await;
    let swapchain = source.open(&instance)?;
    let ctx = GpuContext::request_adapter(instance, swapchain.window_surface(), adapter)
        .await
        .map_err(|err| DisplayError::Context(err.to_string()))?;
    Ok(OpenedDevice { ctx, swapchain })
}

#[derive(Default)]
pub struct DeviceRecovery {
    recovery: Recovery,
    opening: Option<Opening>,
    waited_ms: f32,
    has_shown: bool,
    steady_ms: f32,
}

impl fmt::Debug for DeviceRecovery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceRecovery")
            .field("recovery", &self.recovery)
            .field("opening", &self.opening.is_some())
            .field("waited_ms", &self.waited_ms)
            .field("has_shown", &self.has_shown)
            .field("steady_ms", &self.steady_ms)
            .finish()
    }
}

impl DeviceRecovery {
    pub fn new(recovery: Recovery) -> Self {
        Self {
            recovery,
            ..Self::default()
        }
    }

    pub fn fail(&mut self) {
        self.has_shown = false;
        self.steady_ms = 0.0;
        self.recovery.fail();
    }

    pub const fn show(&mut self) {
        self.has_shown = true;
    }

    pub fn last(&mut self, elapsed_ms: f32) {
        if !core::mem::take(&mut self.has_shown) {
            return;
        }
        self.steady_ms += elapsed_ms.clamp(0.0, LONGEST_STEP_MS);
        if self.steady_ms >= STEADY_MS {
            self.recovery.reset();
        }
    }

    pub const fn is_exhausted(&self) -> bool {
        self.recovery.is_exhausted()
    }

    pub fn retry_now(&mut self) {
        self.recovery.retry_now();
    }

    pub const fn reset(&mut self) {
        self.recovery.reset();
    }

    pub fn progress(
        &mut self,
        elapsed_ms: f32,
        open: impl FnOnce() -> Option<Opening>,
    ) -> Option<Result<OpenedDevice, DisplayError>> {
        if self.opening.is_none() {
            if !self.recovery.due(elapsed_ms) {
                return None;
            }
            self.opening = open();
            self.waited_ms = 0.0;
        }
        let opening = self.opening.as_mut()?;
        let Poll::Ready(result) = opening
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            self.waited_ms += elapsed_ms.clamp(0.0, LONGEST_STEP_MS);
            if self.waited_ms < LONGEST_OPENING_MS {
                return None;
            }
            self.opening = None;
            return Some(Err(DisplayError::Unanswered));
        };
        self.opening = None;
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waiting() -> Opening {
        Box::pin(core::future::pending())
    }

    #[test]
    fn an_opening_without_an_answer_is_given_up_and_started_again() {
        let mut recovery = DeviceRecovery::default();
        let mut openings = 0;
        for _ in 0..2 {
            let mut steps = 0;
            let answer = loop {
                let answer = recovery.progress(500.0, || {
                    openings += 1;
                    Some(waiting())
                });
                steps += 1;
                if let Some(answer) = answer {
                    break answer.err();
                }
                assert!(steps < 100);
            };
            assert_eq!(answer, Some(DisplayError::Unanswered));
            assert_eq!(steps, 20);
        }
        assert_eq!(openings, 2);
    }

    #[test]
    fn only_a_device_that_shows_images_for_five_seconds_forgets_the_failures() {
        const STEP_MS: f32 = 500.0;
        for (steps, shows, is_forgotten) in [(9, true, false), (10, true, true), (20, false, false)]
        {
            let mut recovery = DeviceRecovery::new(Recovery::limited(1));
            recovery.fail();
            for _ in 0..steps {
                if shows {
                    recovery.show();
                }
                recovery.last(STEP_MS);
            }
            recovery.fail();
            assert_eq!(recovery.is_exhausted(), !is_forgotten, "{steps} {shows}");
        }
    }

    #[test]
    fn the_images_of_a_lost_device_do_not_count_for_the_next_one() {
        let mut recovery = DeviceRecovery::new(Recovery::limited(2));
        for _ in 0..3 {
            assert!(!recovery.is_exhausted());
            for _ in 0..3 {
                recovery.show();
                recovery.last(3_600_000.0);
            }
            recovery.fail();
        }
        assert!(recovery.is_exhausted());
    }

    #[test]
    fn a_long_pause_does_not_end_an_opening() {
        let mut recovery = DeviceRecovery::default();
        for _ in 0..9 {
            assert!(recovery.progress(3_600_000.0, || Some(waiting())).is_none());
        }
        assert!(recovery.progress(3_600_000.0, || Some(waiting())).is_some());
    }
}
