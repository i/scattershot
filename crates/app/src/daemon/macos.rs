use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::{MainThreadMarker, available};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSRunningApplication};
use objc2_foundation::NSTimer;

#[expect(
    unsafe_code,
    reason = "AppKit run-loop timer has a raw callback argument"
)]
pub(super) fn handoff_activation(pid: u32, running_pid: &Arc<AtomicU32>) {
    if !available!(macos = 14.0) || yield_activation(pid) {
        return;
    }

    // A bare child process may not be known to AppKit until it starts its UI.
    let running_pid = Arc::clone(running_pid);
    let deadline = Instant::now() + Duration::from_secs(2);
    let callback = RcBlock::new(move |timer: NonNull<NSTimer>| {
        if running_pid.load(Ordering::Relaxed) != pid
            || deadline <= Instant::now()
            || yield_activation(pid)
        {
            // SAFETY: NSTimer passes a live reference to itself for this callback.
            unsafe { timer.as_ref() }.invalidate();
        }
    });
    // SAFETY: The block captures only sendable values and AppKit runs it on
    // the main run loop on which this hotkey callback schedules the timer.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.01, true, &callback) };
}

fn yield_activation(pid: u32) -> bool {
    let main_thread = MainThreadMarker::new().expect("macOS hotkeys run on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    let Some(capture) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
    else {
        return false;
    };
    application.activate();
    application.yieldActivationToApplication(&capture);
    true
}

pub(super) fn run_event_loop() -> Result<(), String> {
    let main_thread = MainThreadMarker::new().expect("the daemon runs on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    if !application.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
        return Err("cannot make the daemon a windowless macOS application".into());
    }
    application.run();
    Ok(())
}
