use super::{Capture, CaptureError};

pub fn grab() -> Result<Capture, CaptureError> {
    Err(CaptureError::Unsupported)
}

pub fn request_permission() {}
