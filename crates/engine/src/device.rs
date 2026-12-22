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

type Opening = Pin<Box<dyn Future<Output = Result<OpenedDevice, DisplayError>>>>;

pub async fn open_device(
    source: SurfaceSource,
    adapter: AdapterChoice,
) -> Result<OpenedDevice, DisplayError> {
    let instance = GpuContext::detect_instance(source.display()).await;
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
}

impl fmt::Debug for DeviceRecovery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceRecovery")
            .field("recovery", &self.recovery)
            .field("opening", &self.opening.is_some())
            .finish()
    }
}

impl DeviceRecovery {
    pub fn fail(&mut self) {
        self.recovery.fail();
    }

    pub const fn is_exhausted(&self) -> bool {
        self.recovery.is_exhausted()
    }

    pub fn reset(&mut self) {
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
        }
        let opening = self.opening.as_mut()?;
        let Poll::Ready(result) = opening
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            return None;
        };
        self.opening = None;
        Some(result)
    }
}
