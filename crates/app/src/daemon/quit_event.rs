//! Lets macOS quit the daemon. Homebrew quits the app before an upgrade and
//! opens it again afterwards, and logging out asks every app to quit; the
//! window toolkit otherwise ignores the request.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, define_class, msg_send, sel};
use objc2_foundation::NSAppleEventManager;

/// `kCoreEventClass` and `kAEQuitApplication`.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "ScattershotQuitHandler"]
    struct QuitHandler;

    impl QuitHandler {
        #[unsafe(method(handleQuit:withReply:))]
        fn handle_quit(&self, _event: &AnyObject, _reply: &AnyObject) {
            // The same shutdown as `killall scattershot`, which gives back any
            // macOS screenshot shortcuts the daemon took over.
            let _ = signal_hook::low_level::raise(signal_hook::consts::SIGTERM);
        }
    }
);

#[expect(
    unsafe_code,
    reason = "Apple event handlers are registered by selector"
)]
pub(super) fn install() {
    // SAFETY: `init` is NSObject's initializer, and the class adds no state.
    let handler: Retained<QuitHandler> = unsafe { msg_send![QuitHandler::alloc(), init] };
    let manager = NSAppleEventManager::sharedAppleEventManager();
    // SAFETY: the handler implements the selector with the signature AppKit
    // calls, and both codes are four-character `u32`s like `AEEventClass`.
    unsafe {
        let _: () = msg_send![
            &manager,
            setEventHandler: &*handler,
            andSelector: sel!(handleQuit:withReply:),
            forEventClass: CORE_EVENT_CLASS,
            andEventID: QUIT_APPLICATION
        ];
    }
    // The manager does not retain its handlers, and this one is needed for
    // the rest of the process.
    std::mem::forget(handler);
}
