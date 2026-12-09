use std::io;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

#[cfg(target_os = "macos")]
mod macos;

#[cfg(not(target_os = "macos"))]
mod other;

#[cfg(target_os = "macos")]
use macos::{handoff_activation, run_event_loop};

#[cfg(not(target_os = "macos"))]
use other::{handoff_activation, run_event_loop};

pub fn run(hotkey: HotKey, out: PathBuf) -> Result<(), String> {
    let out = std::path::absolute(out).map_err(|error| format!("cannot resolve --out: {error}"))?;
    let executable =
        std::env::current_exe().map_err(|error| format!("cannot locate scattershot: {error}"))?;
    let mut command = Command::new(executable);
    command.arg("capture").arg("--out").arg(out);
    let launcher = Mutex::new(CaptureLauncher::new(command));

    let manager = GlobalHotKeyManager::new()
        .map_err(|error| format!("cannot start global hotkeys: {error}"))?;
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.id == hotkey.id() && event.state == HotKeyState::Pressed {
            let mut launcher = launcher.lock().unwrap();
            match launcher.launch() {
                Ok(Some(pid)) => handoff_activation(pid, &launcher.running_pid),
                Ok(None) => eprintln!("scattershot: a capture is already running"),
                Err(error) => eprintln!("scattershot: cannot start a new capture: {error}"),
            }
        }
    }));

    manager
        .register(hotkey)
        .map_err(|error| format!("cannot register {hotkey}: {error}"))?;
    println!("Scattershot: press {hotkey} to capture (Ctrl+C to stop)");
    run_event_loop()
}

struct CaptureLauncher {
    command: Command,
    running_pid: Arc<AtomicU32>,
}

impl CaptureLauncher {
    fn new(command: Command) -> Self {
        Self {
            command,
            running_pid: Arc::new(AtomicU32::new(0)),
        }
    }

    fn launch(&mut self) -> io::Result<Option<u32>> {
        if self.running_pid.load(Ordering::Relaxed) != 0 {
            return Ok(None);
        }

        // Until there is a signed .app bundle, Screen Recording permission
        // belongs to whatever launched the daemon (typically the terminal).
        let mut child = self.command.spawn()?;
        let pid = child.id();
        let running_pid = Arc::clone(&self.running_pid);
        running_pid.store(pid, Ordering::Relaxed);
        std::thread::spawn(move || {
            if let Err(error) = child.wait() {
                eprintln!("scattershot: could not wait for capture process {pid}: {error}");
            }
            running_pid.store(0, Ordering::Relaxed);
        });
        Ok(Some(pid))
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn daemon_reaps_a_capture_without_another_hotkey_press() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "exit 0"]);
        let mut launcher = CaptureLauncher::new(command);
        assert!(launcher.launch().unwrap().is_some());
        wait_until_idle(&launcher);
        assert!(launcher.launch().unwrap().is_some());
        wait_until_idle(&launcher);
    }

    #[test]
    fn daemon_ignores_hotkey_while_a_capture_is_running() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 1"]);
        let mut launcher = CaptureLauncher::new(command);
        assert!(launcher.launch().unwrap().is_some());
        assert_eq!(launcher.launch().unwrap(), None);
        wait_until_idle(&launcher);
    }

    fn wait_until_idle(launcher: &CaptureLauncher) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while launcher.running_pid.load(Ordering::Relaxed) != 0 {
            assert!(Instant::now() < deadline, "capture process was not reaped");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
