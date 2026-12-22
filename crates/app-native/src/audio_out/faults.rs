use cpal::ErrorKind;
use playdqmj1_audio::{OutputFault, OutputNotice};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamEvent {
    Notice(OutputNotice),
    Fault(OutputFault),
}

pub const fn classify(kind: ErrorKind) -> StreamEvent {
    match kind {
        ErrorKind::DeviceChanged => StreamEvent::Notice(OutputNotice::Rerouted),
        ErrorKind::RealtimeDenied => StreamEvent::Notice(OutputNotice::RealtimeDenied),
        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated => {
            StreamEvent::Fault(OutputFault::DeviceUnavailable)
        }
        ErrorKind::DeviceBusy => StreamEvent::Fault(OutputFault::DeviceBusy),
        ErrorKind::HostUnavailable => StreamEvent::Fault(OutputFault::HostUnavailable),
        ErrorKind::PermissionDenied => StreamEvent::Fault(OutputFault::PermissionDenied),
        ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => {
            StreamEvent::Fault(OutputFault::UnsupportedConfig)
        }
        _ => StreamEvent::Fault(OutputFault::StreamFailed),
    }
}

pub fn fault_of(err: &cpal::Error) -> OutputFault {
    match classify(err.kind()) {
        StreamEvent::Fault(fault) => fault,
        StreamEvent::Notice(_) => OutputFault::StreamFailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_backend_error_has_a_class() {
        let faults = [
            (
                ErrorKind::DeviceNotAvailable,
                OutputFault::DeviceUnavailable,
            ),
            (ErrorKind::StreamInvalidated, OutputFault::DeviceUnavailable),
            (ErrorKind::DeviceBusy, OutputFault::DeviceBusy),
            (ErrorKind::HostUnavailable, OutputFault::HostUnavailable),
            (ErrorKind::PermissionDenied, OutputFault::PermissionDenied),
            (ErrorKind::UnsupportedConfig, OutputFault::UnsupportedConfig),
            (ErrorKind::BackendError, OutputFault::StreamFailed),
            (ErrorKind::Other, OutputFault::StreamFailed),
        ];
        for (kind, fault) in faults {
            assert_eq!(classify(kind), StreamEvent::Fault(fault));
        }
    }
}
