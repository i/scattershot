mod pixels;
mod window_list;

use std::{
    process::Command,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::Duration,
};

use block2::RcBlock;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_core_graphics::{
    CGDisplayBounds, CGEvent, CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};
use scattershot_core::{Point, Size};

use super::{Capture, CaptureError, DisplayCapture, window_frames::DesktopWindow};
use crate::screenshot::Screenshot;

const CAPTURE_TIMEOUT: Duration = Duration::from_secs(5);

const SCREEN_RECORDING_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

struct PendingCapture {
    displays: Vec<PendingDisplay>,
    windows: Vec<DesktopWindow>,
    stamp: jiff::Timestamp,
}

struct PendingDisplay {
    bounds: CGRect,
    image: Receiver<Result<Screenshot, CaptureError>>,
}

pub fn grab() -> Result<Capture, CaptureError> {
    if !CGPreflightScreenCaptureAccess() {
        // The request adds Scattershot to the Screen Recording list, but macOS
        // prompts only once per program, and a daemon started by launchd has
        // nowhere to show its error. Opening the setting makes every denied
        // capture visible; the returned error still explains it in the log.
        CGRequestScreenCaptureAccess();
        let _ = Command::new("/usr/bin/open")
            .arg(SCREEN_RECORDING_SETTINGS)
            .status();
        return Err(CaptureError::PermissionDenied);
    }

    let request = request_capture();
    // The first pointer query can be slow; keep it off the screenshot request path.
    let pointer = CGEvent::new(None).map(|event| CGEvent::location(Some(&event)));
    let PendingCapture {
        mut displays,
        windows,
        stamp,
    } = received(request, CAPTURE_TIMEOUT)?;
    if let Some(index) = pointer.and_then(|pointer| {
        displays
            .iter()
            .position(|display| contains(display.bounds, pointer))
    }) {
        displays[..=index].rotate_right(1);
    }
    let local_time = stamp.to_zoned(jiff::tz::TimeZone::system());
    let stamp = local_time.strftime("%Y-%m-%d %H:%M:%S");
    let displays = displays
        .into_iter()
        .enumerate()
        .map(|(index, display)| display.finish(index, &stamp, &windows))
        .collect::<Result<_, _>>()?;
    Ok(Capture { displays })
}

#[expect(
    unsafe_code,
    reason = "ScreenCaptureKit completion handlers are Objective-C blocks"
)]
fn request_capture() -> Receiver<Result<PendingCapture, CaptureError>> {
    let (send, receive) = mpsc::channel();
    let completion = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            autoreleasepool(|_| {
                // SAFETY: Non-null callback arguments live until the completion handler returns.
                let result = unsafe { content.as_ref() }.map_or_else(
                    || Err(framework_error(error, "could not list displays")),
                    start_capture,
                );
                let _ = send.send(result);
            });
        },
    );
    // SAFETY: ScreenCaptureKit copies the heap block for the asynchronous call. Its closure
    // only captures a channel sender and does not rely on which thread runs it.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true,
            true,
            &completion,
        );
    }
    receive
}

#[expect(
    unsafe_code,
    reason = "ScreenCaptureKit display access uses Objective-C bindings"
)]
fn start_capture(content: &SCShareableContent) -> Result<PendingCapture, CaptureError> {
    // SAFETY: The callback supplies live, typed shareable content; its display array is immutable.
    let displays = unsafe { content.displays() };
    if displays.is_empty() {
        return Err(CaptureError::Failed("no displays to capture".into()));
    }

    let stamp = jiff::Timestamp::now();
    let windows = window_list::snapshot()?;
    let displays = displays
        .iter()
        .map(|display| capture_display(&display))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PendingCapture {
        displays,
        windows,
        stamp,
    })
}

fn contains(bounds: CGRect, point: CGPoint) -> bool {
    let x = point.x - bounds.origin.x;
    let y = point.y - bounds.origin.y;
    x >= 0.0 && x < bounds.size.width && y >= 0.0 && y < bounds.size.height
}

#[expect(
    unsafe_code,
    reason = "configuring display capture uses Objective-C bindings"
)]
fn capture_display(display: &SCDisplay) -> Result<PendingDisplay, CaptureError> {
    // SAFETY: The display comes from the shareable-content array and is live.
    let id = unsafe { display.displayID() };
    let bounds = CGDisplayBounds(id);

    let (send, receive) = mpsc::channel();
    let completion = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        autoreleasepool(|_| {
            // SAFETY: A non-null image is valid throughout the callback. The output owns its pixels.
            let result = unsafe { image.as_ref() }.map_or_else(
                || Err(framework_error(error, "no screenshot returned")),
                pixels::rgba,
            );
            let _ = send.send(result);
        });
    });
    // SAFETY: The initialized filter and configuration describe a live display. ScreenCaptureKit
    // copies the block before returning; its captures can safely be used on any thread.
    unsafe {
        let filter = SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::new(),
        );
        let config = SCStreamConfiguration::new();
        let scale = f64::from(filter.pointPixelScale());
        config.setWidth((bounds.size.width * scale).round() as usize);
        config.setHeight((bounds.size.height * scale).round() as usize);
        config.setShowsCursor(false);
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&completion),
        );
    }
    Ok(PendingDisplay {
        bounds,
        image: receive,
    })
}

impl PendingDisplay {
    fn finish(
        self,
        index: usize,
        stamp: &impl std::fmt::Display,
        windows: &[DesktopWindow],
    ) -> Result<DisplayCapture, CaptureError> {
        let mut image = received(self.image, CAPTURE_TIMEOUT)?;
        image.name = if index == 0 {
            format!("Capture {stamp}")
        } else {
            format!("Capture {stamp} (display {})", index + 1)
        };
        let origin = Point::new(self.bounds.origin.x as f32, self.bounds.origin.y as f32);
        let size = Size::new(
            self.bounds.size.width as f32,
            self.bounds.size.height as f32,
        );
        let scale = image.width as f32 / size.width;
        let pixels = Size::new(image.width as f32, image.height as f32);
        let windows = super::window_frames::frames_on_display(windows, origin, scale, pixels);
        Ok(DisplayCapture {
            origin,
            size,
            scale,
            image,
            windows,
        })
    }
}

fn received<T>(
    receiver: Receiver<Result<T, CaptureError>>,
    timeout: Duration,
) -> Result<T, CaptureError> {
    receiver.recv_timeout(timeout).map_err(|error| {
        CaptureError::Failed(
            match error {
                RecvTimeoutError::Timeout => "ScreenCaptureKit did not respond within 5 s",
                RecvTimeoutError::Disconnected => "ScreenCaptureKit dropped the request",
            }
            .into(),
        )
    })?
}

#[expect(
    unsafe_code,
    reason = "ScreenCaptureKit passes a nullable NSError pointer"
)]
fn framework_error(error: *mut NSError, fallback: &str) -> CaptureError {
    // SAFETY: This is called synchronously within the completion handler that owns the NSError.
    let error = unsafe { error.as_ref() };
    CaptureError::Failed(error.map_or_else(
        || fallback.into(),
        |error| error.localizedDescription().to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_out_when_the_framework_keeps_the_callback_without_calling_it() {
        let (send, receive) = mpsc::channel::<Result<(), CaptureError>>();
        let (finished, completion) = mpsc::channel();
        std::thread::spawn(move || {
            finished.send(received(receive, Duration::ZERO)).ok();
        });
        let result = completion
            .recv_timeout(Duration::from_secs(2))
            .expect("waiting for the framework must be bounded");

        assert!(matches!(
            result,
            Err(CaptureError::Failed(message)) if message == "ScreenCaptureKit did not respond within 5 s"
        ));
        assert!(send.send(Ok(())).is_err());
    }
}
