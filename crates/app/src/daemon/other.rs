use std::sync::Arc;
use std::sync::atomic::AtomicU32;

pub(super) fn handoff_activation(_pid: u32, _running_pid: &Arc<AtomicU32>) {}

#[cfg(target_os = "windows")]
pub(super) fn run_event_loop() -> Result<(), String> {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::WindowId;

    struct HotkeyLoop;

    impl ApplicationHandler for HotkeyLoop {
        fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

        fn window_event(
            &mut self,
            _event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            _event: WindowEvent,
        ) {
        }
    }

    EventLoop::new()
        .and_then(|event_loop| event_loop.run_app(&mut HotkeyLoop))
        .map_err(|error| format!("global hotkey event loop failed: {error}"))
}

#[cfg(not(target_os = "windows"))]
pub(super) fn run_event_loop() -> Result<(), String> {
    // The X11 backend owns its event thread; keep the registration alive here.
    loop {
        std::thread::park();
    }
}
